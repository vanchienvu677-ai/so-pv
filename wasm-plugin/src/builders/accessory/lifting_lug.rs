//! 吊耳建造器（HG/T 21574-2018：SP 侧壁板式 / HP 封头板式 / TPB 顶部板式 / AX 轴式吊耳）。

use super::helpers::{arc_chord_r, extrude_axial_lug_profile, extrude_curved_pad};
use super::AccessoryCtx;
use crate::catalog;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::core::cad_ops::create_component;
use crate::store::cmd;
use serde_json::{json, Map, Value};

/// TPB 顶部板式吊耳（封头，HG/T 21574-2018 图 7.0.1）：
/// 矩形垫板贴在封头顶点（含 Ø10 通气孔），立板按 β=20° 外扩正梯形切顶圆沿轴线伸出，销孔沿 Z 向贯穿。
fn create_tpb_head_lug(
    comp_id: u64,
    bname: &str,
    x_surf: f64,
    sign: f64,
    dims: &catalog::LiftingLugDims,
    preview: bool,
) -> Result<(), PluginError> {
    let x_h = x_surf + sign * dims.hole_center_mm;
    let r_top = dims.width_mm * 0.5;
    let beta = dims.taper_angle_deg.clamp(0.0, 35.0).to_radians();
    let dx_t = r_top * beta.sin();
    let dy_t = r_top * beta.cos();
    let dy = dims.hole_center_mm + dx_t;
    let bottom_half = dy_t + dy * beta.tan();

    let pad_w = dims.pad_width_mm.max(bottom_half * 2.0 + 24.0);
    let pad_h = dims.pad_height_mm.max(dims.thickness_mm + 40.0);
    let pad_b = format!("{bname}_垫板");
    let x_pad = if sign >= 0.0 {
        x_surf
    } else {
        x_surf - dims.pad_thk_mm
    };
    // 顶部贴壁垫板：YZ 平面矩形，沿封头轴线方向贴住顶点。
    cmd(
        "sketch.create",
        json!({ "plane": "YZ", "name": format!("草图_TPB垫板_{comp_id}") }),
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
            "sketch": format!("草图_TPB垫板_{comp_id}"),
            "distance": dims.pad_thk_mm,
            "start_offset": x_pad,
            "direction": "positive",
            "operation": "new",
            "body_name": pad_b,
        }),
    )?;

    // 立板：XY 平面按 β=20° 相切外扩正梯形 + 顶部圆弧轮廓，沿 Z 向对称拉伸。
    let bl = [x_surf, -bottom_half];
    let tl = [x_h + sign * dx_t, -dy_t];
    let tr = [x_h + sign * dx_t, dy_t];
    let br = [x_surf, bottom_half];
    cmd(
        "sketch.create",
        json!({ "plane": "XY", "name": format!("草图_TPB吊耳_{comp_id}") }),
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
            "sketch": format!("草图_TPB吊耳_{comp_id}"),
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
        // 垫板侧边 Ø10 通气孔（距边 15 mm，避开立板厚度区间）
        let z_vent = pad_h * 0.5 - 15.0;
        if z_vent > dims.thickness_mm * 0.5 + 8.0 {
            cmd(
                "solid.cylinder",
                json!({
                    "radius": 5.0,
                    "height": dims.pad_thk_mm + 10.0,
                    "base": [x_pad - 5.0, 0.0, z_vent],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "cut",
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

/// SP 侧壁板式吊耳（HG/T 21574-2018 图 9.0.1）：
/// 1—弧形贴壁垫板（H_SP × L_SP × S1，下端开 Ø10 通气孔）；
/// 2—等宽长条吊耳板（宽 H × 厚 S，平行贴焊于垫板外表面并沿轴向 +X 探出，底端开宽 F × 深 L1 倒 U 焊缝槽）；
/// 4—双面系绳环板（外径 ØD1 × 单片厚 S2，同心贴焊在销孔内外两面）；
/// 销孔 ØD 沿径向贯穿。先在 0°（+Y 径向）建模，再绕 +X 旋转至目标方位角。
#[allow(clippy::too_many_arguments)]
fn build_sp_side_lug(
    comp_id: u64,
    bname: &str,
    x_abs: f64,
    r_out: f64,
    angle_deg: f64,
    dims: &catalog::LiftingLugDims,
    preview: bool,
) -> Result<(), PluginError> {
    let r_pad_out = r_out + dims.pad_thk_mm;
    let x_pad_start = x_abs - dims.pad_width_mm * 0.5;
    let x_lug_bot = x_pad_start + dims.pad_bottom_margin_mm;
    let x_hole = x_lug_bot + dims.hole_center_mm;
    let half_h = dims.width_mm * 0.5;
    let r_chord = arc_chord_r(r_pad_out, half_h);
    let y_lug_start = if preview {
        arc_chord_r(r_out, half_h) - 1.5
    } else {
        (r_chord - 1.5).max(r_out + 1.0)
    };
    let y_lug_outer = r_pad_out + dims.thickness_mm;
    let lug_dist = (y_lug_outer - y_lug_start).max(dims.thickness_mm);

    // 显式平面：x_dir=+X（轴向向上），y_dir=-Z（切向），法向 x_dir × y_dir = +Y（径向向外）
    let sk_lug = format!("草图_SP吊耳_{comp_id}");
    cmd(
        "sketch.create",
        json!({
            "plane": {
                "origin": [0.0, y_lug_start, 0.0],
                "x_dir": [1.0, 0.0, 0.0],
                "y_dir": [0.0, 0.0, -1.0],
            },
            "name": sk_lug,
        }),
    )?;
    cmd(
        "sketch.line",
        json!({ "points": [[x_lug_bot, -half_h], [x_hole, -half_h]] }),
    )?;
    cmd(
        "sketch.arc.center_point",
        json!({
            "center": [x_hole, 0.0],
            "start": [x_hole, -half_h],
            "end": [x_hole, half_h],
            "clockwise": false,
        }),
    )?;
    cmd(
        "sketch.line",
        json!({ "points": [[x_hole, half_h], [x_lug_bot, half_h]] }),
    )?;
    cmd(
        "sketch.line",
        json!({ "points": [[x_lug_bot, half_h], [x_lug_bot, -half_h]] }),
    )?;
    cmd(
        "solid.extrude",
        json!({
            "sketch": sk_lug,
            "distance": lug_dist,
            "direction": "positive",
            "operation": "new",
            "body_name": bname,
        }),
    )?;

    if !preview {
        // 1) 吊耳板底部倒 U 形焊缝槽（宽 F × 高 L1，先于垫板切出避免切伤垫板）
        let slot_half = dims.slot_width_mm * 0.5;
        if slot_half >= 10.0 && dims.slot_height_mm > slot_half + 5.0 {
            let slot_arc_x = x_lug_bot + dims.slot_height_mm - slot_half;
            let sk_slot = format!("草图_SP槽孔_{comp_id}");
            cmd(
                "sketch.create",
                json!({
                    "plane": {
                        "origin": [0.0, y_lug_start - 2.0, 0.0],
                        "x_dir": [1.0, 0.0, 0.0],
                        "y_dir": [0.0, 0.0, -1.0],
                    },
                    "name": sk_slot,
                }),
            )?;
            cmd(
                "sketch.line",
                json!({ "points": [[x_lug_bot - 2.0, -slot_half], [slot_arc_x, -slot_half]] }),
            )?;
            cmd(
                "sketch.arc.center_point",
                json!({
                    "center": [slot_arc_x, 0.0],
                    "start": [slot_arc_x, -slot_half],
                    "end": [slot_arc_x, slot_half],
                    "clockwise": false,
                }),
            )?;
            cmd(
                "sketch.line",
                json!({ "points": [[slot_arc_x, slot_half], [x_lug_bot - 2.0, slot_half]] }),
            )?;
            cmd(
                "sketch.line",
                json!({ "points": [[x_lug_bot - 2.0, slot_half], [x_lug_bot - 2.0, -slot_half]] }),
            )?;
            cmd(
                "solid.extrude",
                json!({
                    "sketch": sk_slot,
                    "distance": lug_dist + 4.0,
                    "direction": "positive",
                    "operation": "cut",
                    "targets": [bname],
                }),
            )?;
        }

        // 2) 双面系绳环板（图号 4：外径 ØD1，单片厚 S2，同心贴焊在吊耳板径向内外两面）
        if dims.ring_od_mm > dims.hole_dia_mm + 4.0 && dims.ring_thk_mm > 0.0 {
            let ring_r = dims.ring_od_mm * 0.5;
            // 外侧环板
            cmd(
                "solid.cylinder",
                json!({
                    "radius": ring_r,
                    "height": dims.ring_thk_mm + 1.0,
                    "base": [x_hole, y_lug_outer - 1.0, 0.0],
                    "axis": [0.0, 1.0, 0.0],
                    "operation": "join",
                    "targets": [bname],
                }),
            )?;
            // 内侧环板（限位在筒体外壁 r_out + 0.5 之外，防止内侵筒壁）
            let inner_ring_y = (y_lug_start - dims.ring_thk_mm).max(r_out + 0.5);
            let inner_ring_h = (y_lug_start + 1.0 - inner_ring_y).max(2.0);
            cmd(
                "solid.cylinder",
                json!({
                    "radius": ring_r,
                    "height": inner_ring_h,
                    "base": [x_hole, inner_ring_y, 0.0],
                    "axis": [0.0, 1.0, 0.0],
                    "operation": "join",
                    "targets": [bname],
                }),
            )?;
        }

        // 3) 径向贯穿销孔（ØD）
        let hole_y0 = y_lug_start - dims.ring_thk_mm - 10.0;
        let hole_h = (y_lug_outer + dims.ring_thk_mm + 10.0) - hole_y0;
        cmd(
            "solid.cylinder",
            json!({
                "radius": dims.hole_dia_mm * 0.5,
                "height": hole_h,
                "base": [x_hole, hole_y0, 0.0],
                "axis": [0.0, 1.0, 0.0],
                "operation": "cut",
                "targets": [bname],
            }),
        )?;

        // 4) 弧形贴壁垫板（图号 1：周向弧宽 H_SP × 轴向长 L_SP × 厚 S1）
        extrude_curved_pad(
            &format!("草图_SP垫板_{comp_id}"),
            r_out - 1.5,
            r_pad_out,
            dims.pad_height_mm * 0.5,
            0.0,
            x_pad_start,
            dims.pad_width_mm,
            bname,
        )?;

        // 5) 垫板底部 Ø10 通气孔（位于倒 U 槽底端下方，仅贯通垫板不伤吊耳板）
        let vent_x = x_pad_start + (dims.pad_bottom_margin_mm * 0.5).max(7.5);
        cmd(
            "solid.cylinder",
            json!({
                "radius": 5.0,
                "height": dims.pad_thk_mm + 8.0,
                "base": [vent_x, r_out - 3.0, 0.0],
                "axis": [0.0, 1.0, 0.0],
                "operation": "cut",
                "targets": [bname],
            }),
        )?;
    }

    let rot_x = (-angle_deg).rem_euclid(360.0);
    if rot_x > 1e-6 && (360.0 - rot_x) > 1e-6 {
        cmd(
            "solid.move",
            json!({
                "bodies": [bname],
                "origin": [0.0, 0.0, 0.0],
                "axis": [1.0, 0.0, 0.0],
                "angle": -angle_deg,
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
        control::progress(
            0.2,
            &format!("创建轴式吊耳 {id}：{} ({:.1}t)", ax.spec_code, ax.load_ton),
        );
        let (_cid, cname, bname) = create_component(&format!("LUG_{}", ax.spec_code.replace('-', "_")))?;
        let sag_ax = if !ctx.is_head {
            let rp = (ax.pad_od_mm * 0.5).min(r_out * 0.98);
            r_out - (r_out * r_out - rp * rp).max(0.0).sqrt()
        } else {
            0.0
        };
        let embed_ax = sag_ax + 4.0;
        let base_pt = [x_abs, d[1] * (r_out - embed_ax), d[2] * (r_out - embed_ax)];
        let r_pipe_o = ax.pipe_od_mm * 0.5;
        let r_pipe_i = (r_pipe_o - ax.pipe_thk_mm).max(6.0);
        let is_axa = ax.series == "AXA";
        // HG/T 21574-2018 图 10.0.1-1/2/3：
        // - AXA（10t~30t）：垫板面外伸 L 为管轴，外端焊实心封端挡板 ØD2×S2，管壁距挡板 50 mm 处开 Ø6 排气孔；
        // - AXB（45t~60t）：敞口空心管轴（外伸 L + 2*S2）+ 套焊环形挡板 ØD2×S2（距端面 S2）+ 管内十字交叉筋板；
        // - AXC（75t~300t）：同 AXB + 管内按间距 T 布置井字形交叉筋板。
        let pipe_ext_from_shell = if is_axa {
            ax.pad_thk_mm + ax.length_l_mm
        } else {
            ax.pad_thk_mm + ax.length_l_mm + 2.0 * ax.end_plate_thk_mm
        };
        // 1) 空心管轴毛坯
        cmd(
            "solid.cylinder",
            json!({
                "radius": r_pipe_o,
                "height": pipe_ext_from_shell + embed_ax,
                "base": base_pt,
                "axis": d,
                "operation": "new",
                "body_name": bname,
            }),
        )?;
        if !preview {
            let mut tools: Vec<String> = Vec::new();
            // 2) 挡板（AXA 位于管端外侧实心封端；AXB/AXC 距管口内缩 S2 套焊环形挡板）
            let end_b = format!("{bname}_挡板");
            let end_dist = ax.pad_thk_mm + ax.length_l_mm;
            let end_pt = [
                x_abs,
                d[1] * (r_out + end_dist - 1.0),
                d[2] * (r_out + end_dist - 1.0),
            ];
            cmd(
                "solid.cylinder",
                json!({
                    "radius": ax.end_plate_od_mm * 0.5,
                    "height": ax.end_plate_thk_mm + 1.0,
                    "base": end_pt,
                    "axis": d,
                    "operation": "new",
                    "body_name": end_b,
                }),
            )?;
            tools.push(end_b);
            // 3) 贴合筒体曲率的等厚圆形弧面垫板（ØD1 × S1）
            let pad_b = format!("{bname}_垫板");
            let pad_r = ax.pad_od_mm * 0.5;
            if !ctx.is_head {
                let pad_raw_h = ax.pad_thk_mm + sag_ax + 12.0;
                let pad_raw_base = [
                    x_abs,
                    d[1] * (r_out - sag_ax - 4.0),
                    d[2] * (r_out - sag_ax - 4.0),
                ];
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": pad_r,
                        "height": pad_raw_h,
                        "base": pad_raw_base,
                        "axis": d,
                        "operation": "new",
                        "body_name": pad_b,
                    }),
                )?;
                // 裁剪出与筒体外壁 r_out 严格贴合的内凹弧面
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": (r_out - 1.5).max(10.0),
                        "height": ax.pad_od_mm + 40.0,
                        "base": [x_abs - pad_r - 20.0, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "cut",
                        "targets": [pad_b],
                    }),
                )?;
                // 裁剪出外半径 r_out + pad_thk 的等厚外凸弧面
                let trim_out = format!("{bname}_垫板修剪");
                let r_pad_outer = r_out + ax.pad_thk_mm;
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": r_pad_outer + sag_ax + 30.0,
                        "height": ax.pad_od_mm + 40.0,
                        "base": [x_abs - pad_r - 20.0, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "new",
                        "body_name": trim_out,
                    }),
                )?;
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": r_pad_outer,
                        "height": ax.pad_od_mm + 46.0,
                        "base": [x_abs - pad_r - 23.0, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "cut",
                        "targets": [trim_out],
                    }),
                )?;
                cmd(
                    "solid.combine",
                    json!({
                        "target": pad_b,
                        "tools": [trim_out],
                        "operation": "cut",
                        "keep_tools": false,
                    }),
                )?;
            } else {
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": pad_r,
                        "height": ax.pad_thk_mm + embed_ax,
                        "base": base_pt,
                        "axis": d,
                        "operation": "new",
                        "body_name": pad_b,
                    }),
                )?;
            }
            tools.push(pad_b);
            cmd(
                "solid.combine",
                json!({
                    "target": bname,
                    "tools": tools,
                    "operation": "join",
                    "keep_tools": false,
                }),
            )?;
            // 4) 按图 10.0.1-1/2/3 钻空心管轴内孔并建内部筋板/排气孔
            if is_axa {
                // AXA（图 10.0.1-1）：管轴内孔自筒壁侧钻至挡板内表面（绝不钻穿外端实心封板！）
                let bore_h = ax.pad_thk_mm + ax.length_l_mm + embed_ax + 3.0;
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": r_pipe_i,
                        "height": bore_h,
                        "base": [
                            x_abs,
                            d[1] * (r_out - embed_ax - 4.0),
                            d[2] * (r_out - embed_ax - 4.0),
                        ],
                        "axis": d,
                        "operation": "cut",
                        "targets": [bname],
                    }),
                )?;
                // 严格按图 10.0.1-1：管轴壁距挡板内面 50 mm 处钻 Ø6 排气孔（兼顾工程防鼓爆与零封闭空腔）
                let exhaust_dist = (ax.pad_thk_mm + ax.length_l_mm - 50.0).max(ax.pad_thk_mm + 20.0);
                let ex_axis = ctx.u;
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": 3.0,
                        "height": r_pipe_o + 12.0,
                        "base": [
                            x_abs + d[0] * (r_out + exhaust_dist),
                            d[1] * (r_out + exhaust_dist),
                            d[2] * (r_out + exhaust_dist),
                        ],
                        "axis": ex_axis,
                        "operation": "cut",
                        "targets": [bname],
                    }),
                )?;
            } else {
                // AXB / AXC（图 10.0.1-2 / 10.0.1-3）：敞口空心管轴全贯通 + 内部十字/井字加强筋板
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": r_pipe_i,
                        "height": pipe_ext_from_shell + embed_ax + 12.0,
                        "base": [
                            x_abs,
                            d[1] * (r_out - embed_ax - 4.0),
                            d[2] * (r_out - embed_ax - 4.0),
                        ],
                        "axis": d,
                        "operation": "cut",
                        "targets": [bname],
                    }),
                )?;
                // 内部加强筋板：AXB 十字（offsets=[0]），AXC 井字（offsets=[-T/2, T/2]）
                let rib_offsets: Vec<f64> = if ax.series == "AXC" && ax.rib_pitch_t_mm > 10.0 {
                    vec![-ax.rib_pitch_t_mm * 0.5, ax.rib_pitch_t_mm * 0.5]
                } else {
                    vec![0.0]
                };
                let rib_t = ax.pipe_thk_mm;
                let rib_start_r = r_out + ax.pad_thk_mm + 3.0;
                let rib_len = (pipe_ext_from_shell - ax.pad_thk_mm - 3.0).max(30.0);
                let mut rib_tools = Vec::new();
                for (ri, &off) in rib_offsets.iter().enumerate() {
                    let chord = (r_pipe_i * r_pipe_i - off * off).max(100.0).sqrt() + 4.0;
                    // 方向 A（沿 u 伸展、沿 v 偏置 off）
                    let rb_a = format!("{bname}_加强筋A_{ri}");
                    let sk_a = format!("草图_轴式吊耳筋A_{}_{ri}", id);
                    cmd(
                        "sketch.create",
                        json!({
                            "plane": {
                                "origin": [
                                    x_abs + d[0] * rib_start_r + ctx.v[0] * off,
                                    d[1] * rib_start_r + ctx.v[1] * off,
                                    d[2] * rib_start_r + ctx.v[2] * off,
                                ],
                                "x_dir": d,
                                "y_dir": ctx.u,
                            },
                            "name": sk_a,
                        }),
                    )?;
                    cmd(
                        "sketch.line",
                        json!({
                            "points": [[0.0, -chord], [rib_len, -chord], [rib_len, chord], [0.0, chord]],
                            "closed": true,
                        }),
                    )?;
                    cmd(
                        "solid.extrude",
                        json!({
                            "sketch": sk_a,
                            "distance": rib_t,
                            "start_offset": -rib_t * 0.5,
                            "direction": "positive",
                            "operation": "new",
                            "body_name": rb_a,
                        }),
                    )?;
                    rib_tools.push(rb_a);
                    // 方向 B（沿 v 伸展、沿 u 偏置 off）
                    let rb_b = format!("{bname}_加强筋B_{ri}");
                    let sk_b = format!("草图_轴式吊耳筋B_{}_{ri}", id);
                    cmd(
                        "sketch.create",
                        json!({
                            "plane": {
                                "origin": [
                                    x_abs + d[0] * rib_start_r + ctx.u[0] * off,
                                    d[1] * rib_start_r + ctx.u[1] * off,
                                    d[2] * rib_start_r + ctx.u[2] * off,
                                ],
                                "x_dir": d,
                                "y_dir": ctx.v,
                            },
                            "name": sk_b,
                        }),
                    )?;
                    cmd(
                        "sketch.line",
                        json!({
                            "points": [[0.0, -chord], [rib_len, -chord], [rib_len, chord], [0.0, chord]],
                            "closed": true,
                        }),
                    )?;
                    cmd(
                        "solid.extrude",
                        json!({
                            "sketch": sk_b,
                            "distance": rib_t,
                            "start_offset": -rib_t * 0.5,
                            "direction": "positive",
                            "operation": "new",
                            "body_name": rb_b,
                        }),
                    )?;
                    rib_tools.push(rb_b);
                }
                cmd(
                    "solid.combine",
                    json!({
                        "target": bname,
                        "tools": rib_tools,
                        "operation": "join",
                        "keep_tools": false,
                    }),
                )?;
            }
            // 5) 垫板底部距边缘 15 mm 处 M10（Ø10）通气/信号孔（图 10.0.1 局部放大 I）
            let vent_off = (pad_r - 15.0).max((r_pipe_o + pad_r) * 0.5);
            if vent_off > r_pipe_o + 8.0 && vent_off < pad_r - 6.0 {
                let vent_base = if !ctx.is_head {
                    [
                        x_abs - vent_off,
                        d[1] * (r_out - 4.0),
                        d[2] * (r_out - 4.0),
                    ]
                } else {
                    [
                        x_abs - 4.0,
                        d[1] * (r_out - 4.0) + ctx.u[1] * vent_off,
                        d[2] * (r_out - 4.0) + ctx.u[2] * vent_off,
                    ]
                };
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": 5.0,
                        "height": ax.pad_thk_mm + 16.0,
                        "base": vent_base,
                        "axis": d,
                        "operation": "cut",
                        "targets": [bname],
                    }),
                )?;
            }
        }
        params.insert("lug_style".into(), json!("AX"));
        params.insert("ax_series".into(), json!(ax.series));
        params.insert("ax_spec_code".into(), json!(ax.spec_code));
        params.insert("is_tailing".into(), json!(is_tailing));
        params.insert("lug_role".into(), json!(role_cn));
        params.insert("load_ton".into(), json!(ax.load_ton));
        params.insert("pipe_od_mm".into(), json!(ax.pipe_od_mm));
        params.insert("length_l_mm".into(), json!(ax.length_l_mm));
        params.insert("standard".into(), json!("HG/T 21574-2018"));
        Ok((
            cname,
            bname,
            format!(
                "{role_cn} {} ({:.1}t) Ø{:.0}×{:.0} L={:.0}",
                ax.spec_code, ax.load_ton, ax.pipe_od_mm, ax.pipe_thk_mm, ax.length_l_mm
            ),
        ))
    } else {
        let dims = catalog::lifting_lug_dims_for_series(&style, load_t, input.lug_series);
        control::progress(0.2, &format!("创建吊耳 {id}：{style}-{load_t:.1}t"));
        let (comp_id, cname, bname) = create_component(&format!("LUG_{style}_{load_t:.0}T"))?;

        // 耳板主体：
        // - SP（图 9.0.1）：平贴筒壁垫板、沿轴向探出，含倒 U 焊缝槽 + 双面系绳环板 + 径向销孔；
        // - 封头顶 TPB（图 7.0.1）：贴封头顶点矩形垫板 + β=20° 外扩正梯形立板；
        // - 筒体 HP / TPB（图 8.0.1）：轴向-径向立置 β=20° 外扩正梯形 + 贴壁弧形垫板 + 切向销孔。
        if ctx.is_head && style == "TPB" {
            let sign = if ctx.parent.direction.eq_ignore_ascii_case("-X") {
                -1.0
            } else {
                1.0
            };
            create_tpb_head_lug(comp_id, &bname, x_abs, sign, &dims, preview)?;
        } else if style == "SP" {
            build_sp_side_lug(comp_id, &bname, x_abs, r_out, input.angle_deg, &dims, preview)?;
        } else {
            let pad_thk = dims.pad_thk_mm;
            let r_pad_out = r_out + pad_thk;
            let y_base = if preview {
                arc_chord_r(r_out, dims.thickness_mm * 0.5) - 2.0
            } else {
                (arc_chord_r(r_pad_out, dims.thickness_mm * 0.5) - 2.0).max(r_out + 1.0)
            };
            let y_hole = r_out + dims.hole_center_mm;
            let actual_bottom_w = extrude_axial_lug_profile(
                &format!("草图_吊耳_{comp_id}"),
                x_abs,
                y_base,
                y_hole,
                dims.width_mm / 2.0,
                dims.taper_angle_deg,
                dims.thickness_mm,
                &bname,
            )?;

            if !preview {
                // 弧形贴壁垫板：确保完整包住 β=20° 展开的耳板底边（每侧留足 12 mm 焊脚裕量）
                let pad_x_len = dims.pad_width_mm.max(actual_bottom_w + 24.0);
                let pad_arc_w = dims.pad_height_mm.max(dims.thickness_mm * 3.0);
                extrude_curved_pad(
                    &format!("草图_吊耳垫板_{comp_id}"),
                    r_out - 1.5,
                    r_pad_out,
                    pad_arc_w / 2.0,
                    0.0,
                    x_abs - pad_x_len / 2.0,
                    pad_x_len,
                    &bname,
                )?;
                // 垫板侧边 Ø10 通气孔（距边 15 mm，避开耳板厚度区间）
                let z_vent = pad_arc_w * 0.5 - 15.0;
                if z_vent > dims.thickness_mm * 0.5 + 8.0 {
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": 5.0,
                            "height": pad_thk + 8.0,
                            "base": [x_abs, r_out - 3.0, z_vent],
                            "axis": [0.0, 1.0, 0.0],
                            "operation": "cut",
                            "targets": [bname],
                        }),
                    )?;
                }
                // 切吊装销孔：沿切向 +Z 贯穿耳板。
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": dims.hole_dia_mm / 2.0,
                        "height": dims.thickness_mm + 20.0,
                        "base": [x_abs, y_hole, -dims.thickness_mm / 2.0 - 10.0],
                        "axis": [0.0, 0.0, 1.0],
                        "operation": "cut",
                        "targets": [bname],
                    }),
                )?;
            }

            let rot_x = (-input.angle_deg).rem_euclid(360.0);
            if rot_x > 1e-6 && (360.0 - rot_x) > 1e-6 {
                cmd(
                    "solid.move",
                    json!({
                        "bodies": [bname],
                        "origin": [0.0, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "angle": -input.angle_deg,
                    }),
                )?;
            }
        }
        params.insert("lug_style".into(), json!(style));
        if style == "SP" && !ctx.is_head {
            let x_pad_start = x_abs - dims.pad_width_mm * 0.5;
            let x_hole = x_pad_start + dims.pad_bottom_margin_mm + dims.hole_center_mm;
            let top_tl = ctx.parent.slot.end_mm();
            if x_hole < top_tl - 20.0 {
                params.insert(
                    "clearance_warning".into(),
                    json!("SP 吊耳销孔仍位于直筒段，耳板距筒壁较近可能导致卸扣穿装困难，建议移至上封头切线附近或改用 AX/HP"),
                );
            } else {
                // 按 2:1 椭圆封头（直边 h2≈40 mm）估算销孔中心处的卸扣径向净空（mm）
                let h2_est = 40.0_f64;
                let dx_h = (x_hole - top_tl - h2_est).max(0.0);
                let a = ctx.r_out;
                let b = ctx.parent.di_mm * 0.25 + ctx.parent.thickness_mm;
                let r_head_at_hole = if dx_h >= b {
                    0.0
                } else {
                    a * (1.0 - (dx_h / b).powi(2)).max(0.0).sqrt()
                };
                let inner_r_lug = ctx.r_out + dims.pad_thk_mm - dims.ring_thk_mm.min(dims.pad_thk_mm);
                let clearance = (inner_r_lug - r_head_at_hole).max(0.0);
                params.insert(
                    "head_clearance_mm".into(),
                    json!((clearance * 10.0).round() / 10.0),
                );
                if clearance < 60.0 {
                    params.insert(
                        "clearance_warning".into(),
                        json!(format!(
                            "SP 吊耳销孔距上封头曲面径向净空约 {clearance:.0} mm（<60 mm），大吨位卸扣穿装可能偏紧，建议改用 AX 轴式或 TPB 顶板式吊耳"
                        )),
                    );
                }
            }
        }
        params.insert("is_tailing".into(), json!(is_tailing));
        params.insert("lug_role".into(), json!(role_cn));
        params.insert("load_ton".into(), json!(load_t));
        if let Some(n) = input.lug_series {
            params.insert("lug_series".into(), json!(n));
        }
        params.insert("standard".into(), json!("HG/T 21574-2018"));
        Ok((cname, bname, format!("{role_cn} {style}-{load_t:.1}t")))
    }
}
