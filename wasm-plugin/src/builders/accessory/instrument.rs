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
    // TSG 21-2016 / NB/T 47015-2023：空心 U 形折弯槽钢式铭牌支架（4 mm 钢板托板 + 双支腿）。
    // 卧式：140 沿轴向 X、100 沿切向 tang，双支腿在左右 X = x_abs ± 50；
    // 立式（旋 -90° 后 X → +Z 向上）：横宽 140 沿切向 tang、竖高 100 沿 X，双支腿在左右切向 s = ±50，上下开口排水。
    let plate_t = 4.0;
    let tang = [0.0, d[2], -d[1]];
    let (panel_half_t, panel_x_start, panel_x_len, leg_half_t) = if ctx.is_vertical {
        (70.0, x_abs - 50.0, 100.0, 40.0)
    } else {
        (50.0, x_abs - 70.0, 140.0, 40.0)
    };
    let r_np_in = if ctx.is_head {
        r_out - 2.0
    } else {
        arc_chord_r(r_out, if ctx.is_vertical { 50.0 } else { 40.0 }) - 2.5
    };
    // 1) 铭牌托板 + 铭牌面板主体（140×100×8，前 4 mm 为不锈钢铭牌、后 4 mm 为支架托板）
    extrude_radial_plate(
        &format!("草图_铭牌面板_{comp_id}"),
        r_out + standoff - plate_t,
        r_out + standoff + 4.0,
        panel_half_t,
        input.angle_deg,
        panel_x_start,
        panel_x_len,
        "new",
        &bname,
    )?;
    if !preview {
        // 2) U 形双侧折弯空心支腿（宽 80 mm × 厚 4 mm，左右跨距 100 mm，中间镂空排水）
        let neg_tang = [-tang[0], -tang[1], -tang[2]];
        if ctx.is_vertical {
            let leg_dist = (r_out + standoff - plate_t + 1.0) - r_np_in;
            for (idx, s_leg) in [-50.0_f64, 50.0 - plate_t].iter().enumerate() {
                let sk_leg = format!("草图_铭牌支脚_{comp_id}_{idx}");
                // 右手系验证：(-tang) × [1,0,0] = +d（严格朝塔外挤出）
                cmd(
                    "sketch.create",
                    json!({
                        "plane": {
                            "origin": [x_abs, d[1] * r_np_in, d[2] * r_np_in],
                            "x_dir": neg_tang,
                            "y_dir": [1.0, 0.0, 0.0],
                        },
                        "name": sk_leg,
                    }),
                )?;
                cmd(
                    "sketch.line",
                    json!({
                        "points": [
                            [*s_leg, -leg_half_t],
                            [*s_leg + plate_t, -leg_half_t],
                            [*s_leg + plate_t, leg_half_t],
                            [*s_leg, leg_half_t],
                        ],
                        "closed": true,
                    }),
                )?;
                cmd(
                    "solid.extrude",
                    json!({
                        "sketch": sk_leg,
                        "distance": leg_dist.max(4.0),
                        "direction": "positive",
                        "operation": "join",
                        "targets": [bname],
                    }),
                )?;
            }
        } else {
            for (idx, x_leg) in [x_abs - 50.0, x_abs + 50.0 - plate_t].iter().enumerate() {
                extrude_radial_plate(
                    &format!("草图_铭牌支脚_{comp_id}_{idx}"),
                    r_np_in,
                    r_out + standoff - plate_t + 1.0,
                    leg_half_t,
                    input.angle_deg,
                    *x_leg,
                    plate_t,
                    "join",
                    &bname,
                )?;
            }
        }
        // 3) 凸起边框 + 四角铆钉（TSG 21-2016 / NB/T 47015-2023，单张 DXF 一次挤出，3 次调用）
        let mut np_dxf = String::new();
        // 4 条边框条（宽 5 mm），草图坐标系始终为横向 140 × 竖向 100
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
        let sk_np = format!("草图_铭牌细部_{comp_id}");
        let dxf = format!("0\nSECTION\n2\nENTITIES\n{np_dxf}0\nENDSEC\n0\nEOF\n");
        // 右手系验证：立式 (-tang) × [1,0,0] = +d；卧式 [1,0,0] × tang = +d（均严格朝塔外挤出）
        let (np_x_dir, np_y_dir) = if ctx.is_vertical {
            (neg_tang, [1.0, 0.0, 0.0])
        } else {
            ([1.0, 0.0, 0.0], tang)
        };
        cmd(
            "sketch.create",
            json!({
                "plane": {
                    "origin": [x_abs, d[1] * (r_out + standoff + 3.5), d[2] * (r_out + standoff + 3.5)],
                    "x_dir": np_x_dir,
                    "y_dir": np_y_dir,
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
    params.insert("orientation_layout".into(), json!(if ctx.is_vertical { "vertical_drain" } else { "horizontal" }));
    params.insert("mass_kg".into(), json!(mass_kg));
    Ok((
        cname,
        bname,
        format!("TSG 21-2016 U形铭牌支架 H={standoff:.0} (含边框/铆钉)"),
    ))
}

/// 解析视镜螺栓规格文本（如 "M12" / "M16" / "M20"）为公称直径（mm）。
fn parse_bolt_dia_mm(bolt_spec: &str) -> f64 {
    bolt_spec
        .trim()
        .trim_start_matches(|c: char| !c.is_ascii_digit() && c != '.')
        .parse::<f64>()
        .unwrap_or(16.0)
}

/// 根据用户输入或容器设计压力匹配 NB/T 47017-2011 压力等级与完整标准记录。
pub(super) fn resolve_sight_glass_spec(
    dn: f64,
    pressure_rating: Option<&str>,
    pn_bar: Option<u32>,
    design_pressure_mpa: Option<f64>,
) -> Result<catalog::SightGlassSpec, PluginError> {
    let explicit_rating: Option<String> = pressure_rating
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_uppercase().replace(' ', ""))
        .or_else(|| {
            pn_bar.map(|p| match p {
                6 => "PN0.6".to_string(),
                10 => "PN1.0".to_string(),
                16 => "PN1.6".to_string(),
                25 => "PN2.5".to_string(),
                other => format!("PN{}", (other as f64) / 10.0),
            })
        });

    if let Some(ref rat) = explicit_rating {
        return crate::standards::accessory::find_sight_glass_spec("NB/T 47017-2011", dn, rat)
            .ok_or_else(|| {
                invalid(
                    "pressure_rating",
                    format!("NB/T 47017-2011 无 DN{dn:.0} {rat} 视镜规格，请核对公称直径与压力等级"),
                )
            });
    }

    let auto_rating = match design_pressure_mpa {
        Some(p) if p > 1.6 => "PN2.5",
        Some(p) if p > 1.0 => "PN1.6",
        Some(p) if p > 0.6 => "PN1.0",
        _ => "PN0.6",
    };
    if let Some(spec) =
        crate::standards::accessory::find_sight_glass_spec("NB/T 47017-2011", dn, auto_rating)
    {
        return Ok(spec);
    }
    // 自动选档时若该 DN 最高档低于设计压力（如 DN200 最高 PN1.0 / DN150 最高 PN1.6），回退至该 DN 最高可用档
    crate::standards::accessory::SIGHT_GLASS_SPECS
        .iter()
        .rfind(|r| (r.dn_mm - dn).abs() < 1e-6)
        .copied()
        .ok_or_else(|| {
            invalid("dn", format!("NB/T 47017-2011 无 DN{dn:.0} 视镜规格"))
        })
}

/// 带颈视镜精确轴向分层与止口几何参数（总高严格等于 `spec.total_height_mm`）。
#[derive(Debug, Clone, Copy)]
struct SightGlassLayout {
    gsk_t: f64,
    gap: f64,
    recess_d: f64,
    recess_r: f64,
    view_r: f64,
    h1_base: f64,
    h2_cover: f64,
    neck_h: f64,
    bolt_dia: f64,
}

fn compute_sight_glass_layout(spec: &catalog::SightGlassSpec) -> SightGlassLayout {
    let dn = spec.dn_mm;
    let bolt_dia = parse_bolt_dia_mm(spec.bolt_spec);
    let gsk_t = 3.0_f64;
    let gap = 2.5_f64;
    let recess_d = (spec.glass_thk_mm + 2.0 * gsk_t - gap).max(8.0);
    // 底座法兰厚 h1 需满足止口凹槽底部 ≥12 mm 承压厚，且盲孔旋入深度 ≥1.25×d
    let h1_base = (recess_d + 12.0).max(bolt_dia * 1.35 + 6.0);
    let pn_bonus = if matches!(spec.rating, "PN1.6" | "PN2.5") {
        2.0
    } else {
        0.0
    };
    let h2_cover = (14.0 + (dn - 50.0) * 0.065).clamp(14.0, 26.0).round() + pn_bonus;
    let neck_h = (spec.total_height_mm - h1_base - gap - h2_cover).max(50.0);
    let recess_r = (spec.glass_dia_mm * 0.5 + 1.0)
        .min(spec.bolt_circle_mm * 0.5 - spec.bolt_hole_mm * 0.5 - 1.5);
    let view_r = (spec.glass_dia_mm * 0.5 - 10.0)
        .max(dn * 0.42)
        .min(spec.pipe_od_mm * 0.5 - 5.0);
    SightGlassLayout {
        gsk_t,
        gap,
        recess_d,
        recess_r,
        view_r,
        h1_base,
        h2_cover,
        neck_h,
        bolt_dia,
    }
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
    let spec = resolve_sight_glass_spec(
        dn,
        input.pressure_rating.as_deref(),
        input.pn_bar,
        ctx.design_pressure_mpa,
    )?;
    let lay = compute_sight_glass_layout(&spec);

    control::progress(
        0.2,
        &format!(
            "创建带颈视镜 {id}：NB/T 47017-2011 DN{dn:.0} {}",
            spec.rating
        ),
    );
    let (_cid, cname, bname) = create_component(&format!("SIGHT_GLASS_DN{dn:.0}"))?;
    let base_pt = mount_base;
    let pt_at = |dist: f64| {
        [
            base_pt[0] + d[0] * dist,
            base_pt[1] + d[1] * dist,
            base_pt[2] + d[2] * dist,
        ]
    };

    // 壳体内侧嵌入余量：消除圆筒曲面短节边缘月牙缝
    let r_pipe_o = spec.pipe_od_mm * 0.5;
    let neck_embed = if ctx.is_head {
        ctx.parent.thickness_mm
    } else {
        let sag = if ctx.r_out > r_pipe_o {
            ctx.r_out - (ctx.r_out * ctx.r_out - r_pipe_o * r_pipe_o).sqrt()
        } else {
            0.0
        };
        sag + ctx.parent.thickness_mm
    };

    // 1) 颈部短节（自嵌入处至底座法兰顶面内侧搭接 2 mm）
    cmd(
        "solid.cylinder",
        json!({
            "radius": r_pipe_o,
            "height": lay.neck_h + neck_embed + 2.0,
            "base": pt_at(-neck_embed),
            "axis": d,
            "operation": "new",
            "body_name": bname,
        }),
    )?;

    let glass_body_name = format!("{bname}_视镜玻璃");
    if !preview {
        // 2) 底座法兰（单件厚度 h1_base，与短节合并）
        let flg_b = format!("{bname}_底座法兰");
        cmd(
            "solid.cylinder",
            json!({
                "radius": spec.od_mm * 0.5,
                "height": lay.h1_base,
                "base": pt_at(lay.neck_h),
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

        let z_base_top = lay.neck_h + lay.h1_base;
        let z_recess_bot = z_base_top - lay.recess_d;

        // 3) 底座止口凹槽（容纳下垫片 + 标准玻璃片 + 上垫片下半）
        cmd(
            "solid.cylinder",
            json!({
                "radius": lay.recess_r,
                "height": lay.recess_d + 2.0,
                "base": pt_at(z_recess_bot),
                "axis": d,
                "operation": "cut",
                "targets": [bname],
            }),
        )?;

        // 4) 视窗通孔（贯通颈短节与底座法兰）
        cmd(
            "solid.cylinder",
            json!({
                "radius": lay.view_r,
                "height": z_base_top + neck_embed + 10.0,
                "base": pt_at(-neck_embed - 6.0),
                "axis": d,
                "operation": "cut",
                "targets": [bname],
            }),
        )?;

        // 5) 下密封垫片（外径 = 玻璃外径，内径 = 视窗孔径，玻璃稳压于垫片密封面上）
        let gsk_bot = format!("{bname}_下垫片");
        cmd(
            "solid.cylinder",
            json!({
                "radius": spec.glass_dia_mm * 0.5,
                "height": lay.gsk_t,
                "base": pt_at(z_recess_bot),
                "axis": d,
                "operation": "new",
                "body_name": gsk_bot,
            }),
        )?;
        cmd(
            "solid.cylinder",
            json!({
                "radius": lay.view_r,
                "height": lay.gsk_t + 6.0,
                "base": pt_at(z_recess_bot - 3.0),
                "axis": d,
                "operation": "cut",
                "targets": [gsk_bot],
            }),
        )?;

        // 6) 独立透明视镜玻璃片（NB/T 47017 标准外径/厚度，绝不合入金属本体）
        let z_glass_bot = z_recess_bot + lay.gsk_t;
        cmd(
            "solid.cylinder",
            json!({
                "radius": spec.glass_dia_mm * 0.5,
                "height": spec.glass_thk_mm,
                "base": pt_at(z_glass_bot),
                "axis": d,
                "operation": "new",
                "body_name": glass_body_name,
            }),
        )?;
        cmd(
            "material.assign",
            json!({
                "bodies": [glass_body_name],
                "material": "Glass",
            }),
        )?;
        params.insert("glass_body".into(), json!(glass_body_name));
        append_sub_bodies(params, vec![glass_body_name.clone()]);

        // 7) 上密封垫片（夹在玻璃顶面与压盖底面之间，填满 2.5 mm 压紧微隙）
        let z_gsk_top_bot = z_glass_bot + spec.glass_thk_mm;
        let gsk_top_h = (z_base_top + lay.gap - z_gsk_top_bot).max(lay.gsk_t);
        let gsk_top = format!("{bname}_上垫片");
        cmd(
            "solid.cylinder",
            json!({
                "radius": spec.glass_dia_mm * 0.5,
                "height": gsk_top_h,
                "base": pt_at(z_gsk_top_bot),
                "axis": d,
                "operation": "new",
                "body_name": gsk_top,
            }),
        )?;
        cmd(
            "solid.cylinder",
            json!({
                "radius": lay.view_r,
                "height": gsk_top_h + 6.0,
                "base": pt_at(z_gsk_top_bot - 3.0),
                "axis": d,
                "operation": "cut",
                "targets": [gsk_top],
            }),
        )?;

        // 8) 压盖法兰（标准外径 D、视窗通孔 view_r、标准螺栓通孔）
        let cover = format!("{bname}_压盖");
        let cover_base = pt_at(z_base_top + lay.gap);
        cmd(
            "solid.cylinder",
            json!({
                "radius": spec.od_mm * 0.5,
                "height": lay.h2_cover,
                "base": cover_base,
                "axis": d,
                "operation": "new",
                "body_name": cover,
            }),
        )?;
        cmd(
            "solid.cylinder",
            json!({
                "radius": lay.view_r,
                "height": lay.h2_cover + 12.0,
                "base": pt_at(z_base_top + lay.gap - 6.0),
                "axis": d,
                "operation": "cut",
                "targets": [cover],
            }),
        )?;

        let n_bolts = spec.bolt_count.max(4);
        let r_bc = spec.bolt_circle_mm * 0.5;
        cut_bolt_ring(
            &cover,
            "视镜压盖",
            cover_base,
            d,
            u,
            v,
            r_bc,
            spec.bolt_hole_mm * 0.5,
            n_bolts as usize,
            lay.h2_cover + 4.0,
        )?;
        // 底座盲孔螺纹（自底座底面 +4 mm 起钻至顶面 +2 mm，不钻穿底座背面）
        crate::core::cad_ops::cut_bolt_circle_pattern(
            &bname,
            "视镜底座盲孔",
            pt_at(lay.neck_h),
            d,
            u,
            v,
            r_bc,
            lay.bolt_dia * 0.5,
            4.0,
            lay.h1_base - 2.0,
            n_bolts,
            true,
        )?;

        // 上下垫片与压盖合并为密封压紧体；压盖与底座间留真实垫片与玻璃夹层（不强行布尔融成铁疙瘩）
        cmd(
            "solid.combine",
            json!({
                "target": cover,
                "tools": [gsk_top],
                "operation": "join",
                "touching": "one_body",
                "keep_tools": false,
            }),
        )?;
        cmd(
            "solid.combine",
            json!({
                "target": bname,
                "tools": [gsk_bot],
                "operation": "join",
                "touching": "one_body",
                "keep_tools": false,
            }),
        )?;
        append_sub_bodies(params, vec![cover.clone()]);

        // 9) 盲孔双头螺柱 + 仅前侧压盖外单枚平垫圈 + 单枚六角螺母（背面无螺母无垫圈，绝不切入颈管）
        let (_, nut_h) = hex_nut_dims_mm(lay.bolt_dia);
        let (_, washer_t) = washer_dims_mm(lay.bolt_dia);
        let stud_start = 5.0;
        let stud_top_rel = lay.h1_base + lay.gap + lay.h2_cover;
        let stud_len = (stud_top_rel - stud_start) + washer_t + nut_h + 5.0;
        let neck_pt = pt_at(lay.neck_h);
        let fasteners = add_stud_hex_nuts_ring(
            &bname,
            "视镜",
            neck_pt,
            d,
            u,
            v,
            r_bc,
            lay.bolt_dia,
            stud_start,
            stud_len,
            &[stud_top_rel + washer_t],
            &[stud_top_rel],
            n_bolts,
            true,
        )?;
        append_sub_bodies(params, fasteners);
    }

    params.insert("dn".into(), json!(dn));
    params.insert("rating".into(), json!(spec.rating));
    params.insert("od_mm".into(), json!(spec.od_mm));
    params.insert("bolt_circle_mm".into(), json!(spec.bolt_circle_mm));
    params.insert("bolt_count".into(), json!(spec.bolt_count));
    params.insert("bolt_spec".into(), json!(spec.bolt_spec));
    params.insert("glass_dia_mm".into(), json!(spec.glass_dia_mm));
    params.insert("glass_thk_mm".into(), json!(spec.glass_thk_mm));
    params.insert("view_radius_mm".into(), json!(lay.view_r));
    params.insert("total_height_mm".into(), json!(spec.total_height_mm));
    params.insert("mass_kg".into(), json!(spec.unit_weight_kg));
    params.insert("standard".into(), json!("NB/T 47017-2011"));
    Ok((
        cname,
        bname,
        format!(
            "NB/T 47017-2011 带颈视镜 DN{dn:.0} {} (玻璃Φ{:.0}×{:.0})",
            spec.rating, spec.glass_dia_mm, spec.glass_thk_mm
        ),
    ))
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
        let top_b = format!("{bname}_上接管");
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
            let f1 = format!("{bname}_容器法兰{fi}");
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
            let gsk_b = format!("{bname}_垫片{fi}");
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
            let f2 = format!("{bname}_表体法兰{fi}");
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
            let vb = format!("{bname}_考克阀体{vi}");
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
            let vcore = format!("{bname}_阀芯{vi}");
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
            let stem = format!("{bname}_阀杆{vi}");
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
            let hw = format!("{bname}_手轮{vi}");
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
            let sp1 = format!("{bname}_手轮辐条A_{vi}");
            extrude_local_box(
                &format!("草图_液位计垫圈1_{bname}_{vi}"),
                r_col - 33.0,
                r_col + 33.0,
                uz - 3.5,
                uz + 3.5,
                52.5,
                59.5,
                "new",
                &sp1,
            )?;
            let sp2 = format!("{bname}_手轮辐条B_{vi}");
            extrude_local_box(
                &format!("草图_液位计垫圈2_{bname}_{vi}"),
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
                // 上阀顶部（+up_dir）：放空接管 + 正六角放空丝堵
                let vent_b = format!("{bname}_顶部放空管");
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
                let plug_b = format!("{bname}_顶部丝堵");
                let sk_plug = format!("草图_液位计丝堵_{bname}");
                let hex_r = 12.7_f64; // 对边 S≈22 mm
                let hex_pts: Vec<[f64; 2]> = (0..6)
                    .map(|k| {
                        let a = (k as f64) * std::f64::consts::PI / 3.0;
                        [hex_r * a.cos(), hex_r * a.sin()]
                    })
                    .collect();
                cmd(
                    "sketch.create",
                    json!({
                        "plane": {
                            "origin": p_loc(r_col, uz + 44.0, 0.0),
                            "x_dir": out_dir,
                            "y_dir": side_dir,
                        },
                        "name": sk_plug,
                    }),
                )?;
                cmd("sketch.line", json!({ "points": hex_pts, "closed": true }))?;
                cmd(
                    "solid.extrude",
                    json!({
                        "sketch": sk_plug,
                        "distance": 12.0,
                        "direction": "positive",
                        "operation": "new",
                        "body_name": plug_b,
                    }),
                )?;
                v_tools.push(vent_b);
                v_tools.push(plug_b);
            } else {
                // 下阀底部（-up_dir）：排污接管 + 排污小球阀体 + 侧向排污手柄
                let neg_up = [-up_dir[0], -up_dir[1], -up_dir[2]];
                let drain_p = format!("{bname}_底部排污管");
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
                let drain_v = format!("{bname}_排污阀");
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
                let drain_h = format!("{bname}_排污手柄");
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
        let col_b = format!("{bname}_液位主柱");
        extrude_local_box(
            &format!("草图_液位计框架_{bname}"),
            r_col - 15.0,
            r_col + 17.0,
            u_bot + 16.0,
            u_top - 16.0,
            -22.0,
            22.0,
            "new",
            &col_b,
        )?;
        // 正面观察视窗槽（>900 mm 自动分段并留 28 mm 金属加强筋）+ 独立 Glass 材质玻璃条
        let win_half = ((cdist - 84.0) * 0.5).max(24.0);
        let n_wins = if cdist > 1600.0 {
            3usize
        } else if cdist > 900.0 {
            2usize
        } else {
            1usize
        };
        let win_rib = 28.0_f64;
        let total_win_len = win_half * 2.0;
        let seg_len = ((total_win_len - win_rib * ((n_wins - 1) as f64)) / (n_wins as f64)).max(24.0);
        let mut glass_bodies: Vec<String> = Vec::new();
        for wi in 0..n_wins {
            let wu0 = -win_half + (wi as f64) * (seg_len + win_rib);
            let wu1 = (wu0 + seg_len).min(win_half);
            extrude_local_box(
                &format!("草图_液位计视窗_{bname}_{wi}"),
                r_col + 10.0,
                r_col + 21.0,
                wu0,
                wu1,
                -9.5,
                9.5,
                "cut",
                &col_b,
            )?;
            let gb = format!("{bname}_液位玻璃{wi}");
            extrude_local_box(
                &format!("草图_液位计玻璃_{bname}_{wi}"),
                r_col + 11.0,
                r_col + 16.0,
                wu0 + 0.5,
                wu1 - 0.5,
                -9.0,
                9.0,
                "new",
                &gb,
            )?;
            glass_bodies.push(gb);
        }
        cmd(
            "material.assign",
            json!({ "bodies": glass_bodies, "material": "Glass" }),
        )?;
        params.insert("glass_body".into(), json!(glass_bodies));
        append_sub_bodies(params, glass_bodies);

        // 沿高度等距 U 形螺栓压紧卡箍（仅包住背面与两侧，绝不遮挡正面玻璃板视窗）+ 视窗两侧螺栓凸耳
        let n_clamps = (((win_half * 2.0) / 150.0).round() as usize).clamp(2, 7);
        for ci in 0..n_clamps {
            let uc = if n_clamps == 1 {
                0.0
            } else {
                -win_half * 0.88 + (win_half * 1.76) * (ci as f64) / ((n_clamps - 1) as f64)
            };
            // 背面及两侧 U 形包箍（顶面止于 r_col + 14，低于玻璃外沿避免遮挡正面）
            extrude_local_box(
                &format!("草图_液位计夹箍_{bname}_{ci}"),
                r_col - 18.0,
                r_col + 14.0,
                uc - 6.0,
                uc + 6.0,
                -26.0,
                26.0,
                "join",
                &col_b,
            )?;
            // 视窗两侧压紧螺栓凸耳
            for &(s0, s1) in &[(-25.0_f64, -14.0_f64), (14.0_f64, 25.0_f64)] {
                extrude_local_box(
                    &format!("草图_液位计压耳_{bname}_{ci}_{}", if s0 < 0.0 { 0 } else { 1 }),
                    r_col + 13.0,
                    r_col + 21.0,
                    uc - 5.5,
                    uc + 5.5,
                    s0,
                    s1,
                    "join",
                    &col_b,
                )?;
            }
        }
        // 单侧刻度标尺板（仅装在 -side_dir 左侧，避开右侧手轮）+ 每 50 mm 刻度凹槽
        let scale_b = format!("{bname}_标尺板");
        let scale_half = (win_half + 10.0).min(cdist * 0.5 - 26.0).max(20.0);
        extrude_local_box(
            &format!("草图_液位计标尺_{bname}"),
            r_col + 10.0,
            r_col + 15.0,
            -scale_half,
            scale_half,
            -35.0,
            -19.0,
            "new",
            &scale_b,
        )?;
        let mut tick_dxf = String::new();
        let mut tu = -scale_half + 25.0;
        while tu <= scale_half - 25.0 {
            let s0 = -33.5_f64;
            let s1 = -24.0_f64;
            let u0 = tu - 1.0;
            let u1 = tu + 1.0;
            tick_dxf.push_str(&format!(
                "0\nLINE\n8\n0\n10\n{u0:.4}\n20\n{s0:.4}\n11\n{u1:.4}\n21\n{s0:.4}\n\
                 0\nLINE\n8\n0\n10\n{u1:.4}\n20\n{s0:.4}\n11\n{u1:.4}\n21\n{s1:.4}\n\
                 0\nLINE\n8\n0\n10\n{u1:.4}\n20\n{s1:.4}\n11\n{u0:.4}\n21\n{s1:.4}\n\
                 0\nLINE\n8\n0\n10\n{u0:.4}\n20\n{s1:.4}\n11\n{u0:.4}\n21\n{s0:.4}\n"
            ));
            tu += 50.0;
        }
        if !tick_dxf.is_empty() {
            let sk_tick = format!("草图_液位计刻槽_{bname}");
            let dxf = format!("0\nSECTION\n2\nENTITIES\n{tick_dxf}0\nENDSEC\n0\nEOF\n");
            cmd(
                "sketch.create",
                json!({
                    "plane": {
                        "origin": p_loc(r_col + 13.8, 0.0, 0.0),
                        "x_dir": up_dir,
                        "y_dir": side_dir,
                    },
                    "name": sk_tick,
                }),
            )?;
            cmd(
                "sketch.insert_dxf",
                json!({ "sketch": sk_tick, "text": dxf, "units": "mm", "fixed": true }),
            )?;
            cmd(
                "solid.extrude",
                json!({
                    "sketch": sk_tick,
                    "distance": 3.0,
                    "direction": "positive",
                    "operation": "cut",
                    "targets": [scale_b],
                }),
            )?;
        }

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
            let tag = if idx == 0 { "下法兰" } else { "上法兰" };
            let f_base = p_loc(r_flg, uz, 0.0);
            cut_bolt_ring(&bname, tag, f_base, out_dir, up_dir, side_dir, bc_r, hr_b, n_b, pair_total_thk)?;
            let fasteners = add_stud_hex_nuts_ring(
                &bname,
                tag,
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
        &format!("草图_接地耳_{comp_id}"),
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
        let round_tip = format!("{bname}_圆弧端");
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
            "接地螺栓",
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sight_glass_resolves_pressure_rating_and_rejects_missing_explicit_combo() {
        // 1.6 MPa 自动匹配 PN1.6
        let sp = resolve_sight_glass_spec(80.0, None, None, Some(1.6)).unwrap();
        assert_eq!(sp.rating, "PN1.6");
        assert_eq!(sp.od_mm, 175.0);
        assert_eq!(sp.bolt_circle_mm, 135.0);
        assert_eq!(sp.bolt_count, 8);
        assert_eq!(sp.bolt_spec, "M16");
        assert_eq!(sp.glass_dia_mm, 100.0);
        assert_eq!(sp.glass_thk_mm, 18.0);

        // 显式指定不存在的 DN200 PN2.5 应报错
        assert!(resolve_sight_glass_spec(200.0, Some("PN2.5"), None, None).is_err());
        // 自动选档 DN200 面对 1.6 MPa 应回退至 DN200 最高可用档 PN1.0
        let dn200 = resolve_sight_glass_spec(200.0, None, None, Some(1.6)).unwrap();
        assert_eq!(dn200.rating, "PN1.0");
    }

    #[test]
    fn sight_glass_layout_preserves_total_height_and_prevents_bolt_interference() {
        for spec in crate::standards::accessory::SIGHT_GLASS_SPECS {
            let lay = compute_sight_glass_layout(spec);
            let total = lay.neck_h + lay.h1_base + lay.gap + lay.h2_cover;
            assert!(
                (total - spec.total_height_mm).abs() < 1e-6,
                "DN{} {} 总高不一致: {total} vs {}",
                spec.dn_mm,
                spec.rating,
                spec.total_height_mm
            );
            let bolt_hole_in = spec.bolt_circle_mm * 0.5 - spec.bolt_hole_mm * 0.5;
            assert!(
                lay.recess_r < bolt_hole_in - 1.0,
                "DN{} {} 止口半径 {} 与螺栓孔内缘 {} 干涉",
                spec.dn_mm,
                spec.rating,
                lay.recess_r,
                bolt_hole_in
            );
            assert!(lay.view_r < spec.glass_dia_mm * 0.5 - 6.0);
            assert!(lay.h1_base >= lay.recess_d + 12.0);
        }
    }
}
