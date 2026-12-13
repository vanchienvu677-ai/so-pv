//! 吊耳建造器（HG/T 21574-2018：SP 侧壁板式 / HP 封头板式 / TPB 顶部板式 / AX 轴式吊耳）。

use super::helpers::{
    arc_chord_r, extrude_curved_pad, extrude_radial_gusset, extrude_radial_lug_profile,
    extrude_radial_plate,
};
use super::AccessoryCtx;
use crate::catalog;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::core::cad_ops::create_component;
use crate::store::cmd;
use serde_json::{json, Map, Value};

/// TPB 顶部板式吊耳（封头）：水平顶板贴在封头顶点，立板沿轴线伸出，销孔沿 Z 向贯穿。
fn create_tpb_head_lug(
    comp_id: u64,
    bname: &str,
    x_surf: f64,
    sign: f64,
    dims: &catalog::LiftingLugDims,
    preview: bool,
) -> Result<(), PluginError> {
    let pad_w = dims.pad_width_mm.max(dims.width_mm);
    let pad_h = dims.pad_height_mm.max(dims.width_mm);
    let pad_b = format!("{bname}_pad");
    let x_pad = if sign >= 0.0 {
        x_surf
    } else {
        x_surf - dims.pad_thk_mm
    };
    // 顶部水平垫板：YZ 平面矩形，沿封头轴线方向贴住顶点。
    cmd(
        "sketch.create",
        json!({ "plane": "YZ", "name": format!("Sk_TpbPad_{comp_id}") }),
    )?;
    cmd(
        "sketch.line",
        json!({
            "points": [
                [-pad_w / 2.0, -pad_h / 2.0],
                [pad_w / 2.0, -pad_h / 2.0],
                [pad_w / 2.0, pad_h / 2.0],
                [-pad_w / 2.0, pad_h / 2.0],
            ],
            "closed": true,
        }),
    )?;
    cmd(
        "solid.extrude",
        json!({
            "sketch": format!("Sk_TpbPad_{comp_id}"),
            "distance": dims.pad_thk_mm,
            "start_offset": x_pad,
            "direction": "positive",
            "operation": "new",
            "body_name": pad_b,
        }),
    )?;

    // 立板：XY 平面内按“底宽—孔心宽—顶部半圆”轮廓，沿 Z 向拉伸厚度。
    let x_h = x_surf + sign * dims.hole_center_mm;
    let half_w = dims.width_mm / 2.0;
    let bottom_half = dims.bottom_width_mm / 2.0;
    let bl = [x_surf, -bottom_half];
    let tl = [x_h, -half_w];
    let tr = [x_h, half_w];
    let br = [x_surf, bottom_half];
    cmd(
        "sketch.create",
        json!({ "plane": "XY", "name": format!("Sk_TpbLug_{comp_id}") }),
    )?;
    cmd("sketch.line", json!({ "points": [bl, tl] }))?;
    cmd(
        "sketch.arc.center_point",
        json!({
            "center": [x_h, 0.0],
            "start": tl,
            "end": tr,
            "clockwise": sign < 0.0,
        }),
    )?;
    cmd("sketch.line", json!({ "points": [tr, br] }))?;
    cmd("sketch.line", json!({ "points": [br, bl] }))?;
    cmd(
        "solid.extrude",
        json!({
            "sketch": format!("Sk_TpbLug_{comp_id}"),
            "distance": dims.thickness_mm,
            "start_offset": -dims.thickness_mm / 2.0,
            "direction": "positive",
            "operation": "new",
            "body_name": bname,
        }),
    )?;
    cmd(
        "solid.combine",
        json!({
            "target": bname,
            "tools": [pad_b],
            "operation": "join",
            "keep_tools": false,
        }),
    )?;

    if !preview {
        let gusset_t = (dims.thickness_mm * 0.65).clamp(6.0, 24.0);
        let gusset_h = (dims.hole_center_mm - dims.hole_dia_mm * 0.5 - 8.0)
            .min(dims.height_mm * 0.48)
            .max(30.0);
        let gusset_base = dims.width_mm * 0.38;
        for (gi, sgn) in [-1.0_f64, 1.0_f64].iter().enumerate() {
            let z_center = sgn * (dims.thickness_mm / 2.0 + gusset_t / 2.0);
            let sk = format!("Sk_TpbGusset_{comp_id}_{gi}");
            cmd("sketch.create", json!({ "plane": "XY", "name": sk }))?;
            cmd(
                "sketch.line",
                json!({
                    "points": [
                        [x_surf, -gusset_base / 2.0],
                        [x_surf, gusset_base / 2.0],
                        [x_surf + sign * gusset_h, 0.0],
                    ],
                    "closed": true,
                }),
            )?;
            cmd(
                "solid.extrude",
                json!({
                    "sketch": sk,
                    "distance": gusset_t,
                    "start_offset": z_center - gusset_t / 2.0,
                    "direction": "positive",
                    "operation": "join",
                    "targets": [bname],
                }),
            )?;
        }
        // 销孔沿 Z 向贯穿立板。
        cmd(
            "solid.cylinder",
            json!({
                "radius": dims.hole_dia_mm / 2.0,
                "height": dims.thickness_mm + 20.0,
                "base": [x_h, 0.0, -dims.thickness_mm / 2.0 - 10.0],
                "axis": [0.0, 0.0, 1.0],
                "operation": "cut",
                "targets": [bname],
            }),
        )?;
    }
    Ok(())
}

pub(super) fn build_lifting_lug(
    ctx: &AccessoryCtx<'_>,
    lug_style: &str,
    params: &mut Map<String, Value>,
) -> Result<(String, String, String), PluginError> {
    let input = ctx.input;
    let id = ctx.id;
    let x_abs = ctx.x_abs;
    let r_out = ctx.r_out;
    let d = ctx.d;
    let preview = ctx.preview;

    let style = lug_style.to_string();
    let is_tailing = input.is_tailing.unwrap_or(false);
    let role_cn = if is_tailing { "溜尾吊耳" } else { "主吊耳" };
    let load_t = input.load_ton.unwrap_or(5.0);
    crate::standards::spec::validate_lifting_lug_spec(&style, load_t)?;
    if style == "AX" {
        let ax = catalog::ax_trunnion_lug_dims(load_t);
        control::progress(0.2, &format!("创建轴式吊耳 {id}：AX-{load_t:.1}t"));
        let (_cid, cname, bname) = create_component(&format!("LUG_AX_{load_t:.0}T"))?;
        let sag_ax = if !ctx.is_head {
            let rp = (ax.pad_od_mm * 0.5).min(r_out * 0.98);
            r_out - (r_out * r_out - rp * rp).max(0.0).sqrt()
        } else {
            0.0
        };
        let embed_ax = sag_ax + 4.0;
        let base_pt = [x_abs, d[1] * (r_out - embed_ax), d[2] * (r_out - embed_ax)];
        cmd(
            "solid.cylinder",
            json!({
                "radius": ax.pipe_od_mm * 0.5,
                "height": ax.length_l_mm + embed_ax,
                "base": base_pt,
                "axis": d,
                "operation": "new",
                "body_name": bname,
            }),
        )?;
        if !preview {
            // 端部挡板 + 贴壁圆形加强垫板（按壳体曲率矢高加深内插，避免边缘月牙缝）
            let end_b = format!("{bname}_end");
            let end_pt = [
                x_abs,
                d[1] * (r_out + ax.length_l_mm - ax.end_plate_thk_mm),
                d[2] * (r_out + ax.length_l_mm - ax.end_plate_thk_mm),
            ];
            cmd(
                "solid.cylinder",
                json!({
                    "radius": ax.end_plate_od_mm * 0.5,
                    "height": ax.end_plate_thk_mm,
                    "base": end_pt,
                    "axis": d,
                    "operation": "new",
                    "body_name": end_b,
                }),
            )?;
            let pad_b = format!("{bname}_pad");
            cmd(
                "solid.cylinder",
                json!({
                    "radius": ax.pad_od_mm * 0.5,
                    "height": ax.pad_thk_mm + embed_ax,
                    "base": base_pt,
                    "axis": d,
                    "operation": "new",
                    "body_name": pad_b,
                }),
            )?;
            cmd(
                "solid.combine",
                json!({
                    "target": bname,
                    "tools": [end_b, pad_b],
                    "operation": "join",
                    "keep_tools": false,
                }),
            )?;
        }
        params.insert("lug_style".into(), json!("AX"));
        params.insert("is_tailing".into(), json!(is_tailing));
        params.insert("lug_role".into(), json!(role_cn));
        params.insert("load_ton".into(), json!(load_t));
        params.insert("pipe_od_mm".into(), json!(ax.pipe_od_mm));
        params.insert("length_l_mm".into(), json!(ax.length_l_mm));
        params.insert("standard".into(), json!("HG/T 21574-2018"));
        Ok((
            cname,
            bname,
            format!(
                "{role_cn} AX-{load_t:.1}t Ø{:.0}×L{:.0}",
                ax.pipe_od_mm, ax.length_l_mm
            ),
        ))
    } else {
        let dims = catalog::lifting_lug_dims_for(&style, load_t);
        control::progress(0.2, &format!("创建吊耳 {id}：{style}-{load_t:.1}t"));
        let (comp_id, cname, bname) = create_component(&format!("LUG_{style}_{load_t:.0}T"))?;

        // 耳板主体：SP/HP/TPB 均按 HG/T 21574 的底宽、孔心宽、顶部半圆轮廓拉伸。
        // HP/TPB 再叠加各自的垫板、顶板和三角加强筋，不再用矩形平板代替。
        if ctx.is_head && style == "TPB" {
            let sign = if ctx.parent.direction.eq_ignore_ascii_case("-X") {
                -1.0
            } else {
                1.0
            };
            create_tpb_head_lug(comp_id, &bname, x_abs, sign, &dims, preview)?;
        } else if style == "SP" || style == "HP" || style == "TPB" {
            let bottom_half = dims.bottom_width_mm / 2.0;
            // TPB 挂于筒体时无底垫板，基准必须回落到 r_out；HP/TPB（及底宽超出圆垫板的 SP）按弦高加深埋入
            let r_base = if style == "TPB" {
                if ctx.is_head {
                    r_out - 2.0
                } else {
                    arc_chord_r(r_out, bottom_half) - 2.0
                }
            } else if style == "HP" && !ctx.is_head {
                arc_chord_r(r_out + dims.pad_thk_mm, bottom_half) - 2.0
            } else if style == "SP" && !ctx.is_head && dims.bottom_width_mm > dims.pad_dia_mm {
                arc_chord_r(r_out, bottom_half) - 2.0
            } else {
                r_out + dims.pad_thk_mm - 1.5
            };
            extrude_radial_lug_profile(
                &format!("Sk_Lug_{comp_id}"),
                r_base,
                r_out + dims.hole_center_mm,
                dims.width_mm / 2.0,
                bottom_half,
                input.angle_deg,
                x_abs - dims.thickness_mm / 2.0,
                dims.thickness_mm,
                &bname,
            )?;
        } else {
            extrude_radial_plate(
                &format!("Sk_Lug_{comp_id}"),
                r_out - 2.0,
                r_out + dims.height_mm,
                dims.thickness_mm / 2.0,
                input.angle_deg,
                x_abs - dims.width_mm / 2.0,
                dims.width_mm,
                "new",
                &bname,
            )?;
        }

        if !preview && !(ctx.is_head && style == "TPB") {
            // SP：圆形贴壁垫板；HP：弧形贴壁垫板；TPB：顶部水平垫板。
            if style == "TPB" {
                extrude_radial_plate(
                    &format!("Sk_LugTop_{comp_id}"),
                    r_out + dims.height_mm - dims.thickness_mm,
                    r_out + dims.height_mm + 4.0,
                    dims.thickness_mm * 1.8,
                    input.angle_deg,
                    x_abs - dims.width_mm * 0.65,
                    dims.width_mm * 1.3,
                    "join",
                    &bname,
                )?;
            } else if style == "HP" {
                // HP 卧式设备板式吊耳：弧形贴壁垫板，沿筒体轴向展开并贴合外圆。
                extrude_curved_pad(
                    &format!("Sk_LugPad_{comp_id}"),
                    r_out - 1.5,
                    r_out + dims.pad_thk_mm,
                    dims.pad_width_mm / 2.0,
                    input.angle_deg,
                    x_abs - dims.pad_height_mm / 2.0,
                    dims.pad_height_mm,
                    &bname,
                )?;
            } else {
                // SP 板式吊耳：圆形贴壁垫板，直径取标准 D1，厚度取 S1（计入壳体曲率矢高避免月牙缝）。
                let sag_sp = if !ctx.is_head {
                    let rp = (dims.pad_dia_mm * 0.5).min(r_out * 0.98);
                    r_out - (r_out * r_out - rp * rp).max(0.0).sqrt()
                } else {
                    0.0
                };
                let embed_sp = sag_sp + 2.0;
                let pad_b = format!("{bname}_pad");
                let pad_base = [x_abs, d[1] * (r_out - embed_sp), d[2] * (r_out - embed_sp)];
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": dims.pad_dia_mm / 2.0,
                        "height": dims.pad_thk_mm + embed_sp,
                        "base": pad_base,
                        "axis": d,
                        "operation": "new",
                        "body_name": pad_b,
                    }),
                )?;
                cmd(
                    "solid.combine",
                    json!({
                        "target": bname,
                        "tools": [pad_b],
                        "operation": "join",
                        "keep_tools": false,
                    }),
                )?;
            }
            // HP/TPB 的三角加强筋：两侧各一块，连接耳板与垫板/顶板。
            if style == "HP" || style == "TPB" {
                let gusset_t = (dims.thickness_mm * 0.65).clamp(6.0, 24.0);
                let gusset_h = (dims.hole_center_mm - dims.hole_dia_mm * 0.5 - 8.0)
                    .min(dims.height_mm * 0.52)
                    .max(30.0);
                let gusset_half_base = dims.thickness_mm * 1.05;
                let r_gusset_base = if ctx.is_head {
                    r_out - 1.5
                } else {
                    arc_chord_r(r_out, gusset_half_base) - 2.0
                };
                for (gi, sgn) in [-1.0_f64, 1.0_f64].iter().enumerate() {
                    let gx = x_abs + sgn * (dims.thickness_mm * 0.5 + gusset_t * 0.5 - 0.5);
                    extrude_radial_gusset(
                        &format!("Sk_LugGusset_{comp_id}_{gi}"),
                        r_gusset_base,
                        r_out + gusset_h,
                        gusset_half_base,
                        dims.thickness_mm * 0.35,
                        input.angle_deg,
                        gx - gusset_t / 2.0,
                        gusset_t,
                        "join",
                        &bname,
                    )?;
                }
            }
            // 切吊装销孔：孔轴沿耳板厚度方向（X 向），贯穿整块耳板。
            let r_hole = r_out + dims.hole_center_mm;
            let hole_base = [
                x_abs - dims.thickness_mm / 2.0 - 10.0,
                d[1] * r_hole,
                d[2] * r_hole,
            ];
            cmd(
                "solid.cylinder",
                json!({
                    "radius": dims.hole_dia_mm / 2.0,
                    "height": dims.thickness_mm + 20.0,
                    "base": hole_base,
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "cut",
                    "targets": [bname],
                }),
            )?;
        }
        params.insert("lug_style".into(), json!(style));
        params.insert("is_tailing".into(), json!(is_tailing));
        params.insert("lug_role".into(), json!(role_cn));
        params.insert("load_ton".into(), json!(load_t));
        params.insert("standard".into(), json!("HG/T 21574-2018"));
        Ok((cname, bname, format!("{role_cn} {style}-{load_t:.1}t")))
    }
}
