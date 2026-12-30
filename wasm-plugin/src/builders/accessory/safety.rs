//! 安全附件与管件建造器：弹簧安全阀（GB/T 12243-2021）、爆破片安全装置（GB/T 567.1-2012）、
//! 呼吸阀（SY/T 0511.1-2010）、阻火器（GB 5908-2024）、钢制 90° 对焊弯头（GB/T 12459-2025）。

use super::helpers::{add_flange_fasteners_and_gasket, cut_bolt_ring};
use super::AccessoryCtx;
use crate::catalog;
use crate::core::cad_ops::{
    add_stud_hex_nuts_ring, annular_ring_op, append_sub_bodies, create_component, hex_nut_dims_mm,
    washer_dims_mm,
};
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::store::cmd;
use serde_json::{json, Map, Value};
use std::f64::consts::PI;

struct MountNozzleStub {
    valve_base: [f64; 3],
    pair_base: [f64; 3],
    pair_thk: f64,
    stub_offset: f64,
    valve_axis: [f64; 3],
    valve_u: [f64; 3],
    valve_v: [f64; 3],
    is_elbow: bool,
    elbow_reach: f64,
    elbow_bend_r: f64,
    tools: Vec<String>,
}

fn norm3(v: [f64; 3]) -> [f64; 3] {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if n > 1e-12 {
        [v[0] / n, v[1] / n, v[2] / n]
    } else {
        [1.0, 0.0, 0.0]
    }
}

fn rot_axis_angle(bx: [f64; 3], by: [f64; 3]) -> Option<([f64; 3], f64)> {
    let x = norm3(bx);
    let dot_xy = x[0] * by[0] + x[1] * by[1] + x[2] * by[2];
    let y = norm3([
        by[0] - dot_xy * x[0],
        by[1] - dot_xy * x[1],
        by[2] - dot_xy * x[2],
    ]);
    let z = [
        x[1] * y[2] - x[2] * y[1],
        x[2] * y[0] - x[0] * y[2],
        x[0] * y[1] - x[1] * y[0],
    ];
    let cos_t = ((x[0] + y[1] + z[2] - 1.0) * 0.5).clamp(-1.0, 1.0);
    let theta = cos_t.acos();
    if theta < 1e-7 {
        return None;
    }
    if PI - theta < 1e-4 {
        let cols = [
            [x[0] + 1.0, x[1], x[2]],
            [y[0], y[1] + 1.0, y[2]],
            [z[0], z[1], z[2] + 1.0],
        ];
        let best = cols
            .into_iter()
            .max_by(|a, b| {
                let na = a[0] * a[0] + a[1] * a[1] + a[2] * a[2];
                let nb = b[0] * b[0] + b[1] * b[1] + b[2] * b[2];
                na.partial_cmp(&nb).unwrap_or(std::cmp::Ordering::Equal)
            })
            .unwrap_or([0.0, 0.0, 1.0]);
        return Some((norm3(best), 180.0));
    }
    let axis = norm3([y[2] - z[1], z[0] - x[2], x[1] - y[0]]);
    Some((axis, theta.to_degrees()))
}

/// 立式容器筒壁侧壁安装安全阀/呼吸阀/阻火器时，用水平短接管 + 90° 解析圆环弯头将其转为严格竖直向上（+X，旋 -90° 后为 +Z）。
#[allow(clippy::too_many_arguments)]
fn build_vertical_elbow_stub(
    bname: &str,
    mount_base: [f64; 3],
    d: [f64; 3],
    pipe_r: f64,
    flg_std: &catalog::FlangeDims,
    gsk_r_out: f64,
    gsk_r_in: f64,
) -> Result<MountNozzleStub, PluginError> {
    let flg_r = flg_std.od_mm * 0.5;
    let flg_t = flg_std.thickness_mm.max(14.0);
    let gsk_t = 4.5;
    let reach = (flg_r + 65.0).max(105.0);
    let bend_r = (pipe_r * 3.0).clamp(45.0, 140.0);
    let valve_axis = [1.0, 0.0, 0.0];
    let valve_u = d; // 排放口背离塔体朝径向外侧
    let valve_v = [
        valve_axis[1] * valve_u[2] - valve_axis[2] * valve_u[1],
        valve_axis[2] * valve_u[0] - valve_axis[0] * valve_u[2],
        valve_axis[0] * valve_u[1] - valve_axis[1] * valve_u[0],
    ];

    let bore_r = (pipe_r - (pipe_r * 0.14).clamp(3.0, 8.0)).max(6.0);
    // 1) 水平容器侧厚壁加强管座（外径 pipe_r + 3.0，消除与同径 90° 弯头入口 360° 零角相切退化），并切出通流内孔
    let stub_pipe = format!("{bname}_接管短节");
    cmd(
        "solid.cylinder",
        json!({
            "radius": pipe_r + 3.0,
            "height": reach + 8.0,
            "base": [
                mount_base[0] - d[0] * 6.0,
                mount_base[1] - d[1] * 6.0,
                mount_base[2] - d[2] * 6.0,
            ],
            "axis": d,
            "operation": "new",
            "body_name": stub_pipe,
        }),
    )?;
    cmd(
        "solid.cylinder",
        json!({
            "radius": bore_r,
            "height": reach + 20.0,
            "base": [
                mount_base[0] - d[0] * 12.0,
                mount_base[1] - d[1] * 12.0,
                mount_base[2] - d[2] * 12.0,
            ],
            "axis": d,
            "operation": "cut",
            "targets": [stub_pipe],
        }),
    )?;

    // 2) 90° 解析圆环回转弯头（3 段 120° 弧防劣弧 + 92° 内孔全贯通切除消除实心弯头）
    let sk_bend = format!("草图_转竖弯头_{bname}");
    let elbow_b = format!("{bname}_转竖弯头");
    crate::core::geom::sketch_circle_xz(&sk_bend, bend_r, pipe_r)?;
    cmd(
        "solid.revolve",
        json!({
            "sketch": sk_bend,
            "axis": { "type": "world", "axis": "Z" },
            "angle": 90.0,
            "profiles": "all",
            "operation": "new",
            "body_name": elbow_b,
        }),
    )?;
    let sk_bore = format!("草图_转竖弯头内孔_{bname}");
    let bore_b = format!("{bname}_转竖弯头内孔");
    crate::core::geom::sketch_circle_xz(&sk_bore, bend_r, bore_r)?;
    cmd(
        "solid.revolve",
        json!({
            "sketch": sk_bore,
            "axis": { "type": "world", "axis": "Z" },
            "angle": 92.0,
            "profiles": "all",
            "operation": "new",
            "body_name": bore_b,
        }),
    )?;
    cmd(
        "solid.move",
        json!({
            "bodies": [bore_b],
            "origin": [0.0, 0.0, 0.0],
            "axis": [0.0, 0.0, 1.0],
            "angle": -1.0,
        }),
    )?;
    cmd(
        "solid.combine",
        json!({
            "target": elbow_b,
            "tools": [bore_b],
            "operation": "cut",
            "keep_tools": false,
        }),
    )?;
    cmd(
        "solid.move",
        json!({
            "bodies": [elbow_b],
            "translate": [-bend_r, 0.0, 0.0],
        }),
    )?;
    if let Some((ra, ang)) = rot_axis_angle([-1.0, 0.0, 0.0], d) {
        cmd(
            "solid.move",
            json!({
                "bodies": [elbow_b],
                "origin": [0.0, 0.0, 0.0],
                "axis": ra,
                "angle": ang,
            }),
        )?;
    }
    let elbow_in = [
        mount_base[0] + d[0] * reach,
        mount_base[1] + d[1] * reach,
        mount_base[2] + d[2] * reach,
    ];
    cmd(
        "solid.move",
        json!({
            "bodies": [elbow_b],
            "translate": elbow_in,
        }),
    )?;

    // 3) 弯头顶面配对法兰 + 密封垫片（朝 +X 向上）
    let elbow_out = [
        elbow_in[0] + valve_axis[0] * bend_r + d[0] * bend_r,
        elbow_in[1] + valve_axis[1] * bend_r + d[1] * bend_r,
        elbow_in[2] + valve_axis[2] * bend_r + d[2] * bend_r,
    ];
    let stub_flg = format!("{bname}_配对法兰");
    cmd(
        "solid.cylinder",
        json!({
            "radius": flg_r,
            "height": flg_t + 2.0,
            "base": [
                elbow_out[0] - valve_axis[0] * 2.0,
                elbow_out[1] - valve_axis[1] * 2.0,
                elbow_out[2] - valve_axis[2] * 2.0,
            ],
            "axis": valve_axis,
            "operation": "new",
            "body_name": stub_flg,
        }),
    )?;
    cmd(
        "solid.cylinder",
        json!({
            "radius": bore_r,
            "height": flg_t + 10.0,
            "base": [
                elbow_out[0] - valve_axis[0] * 5.0,
                elbow_out[1] - valve_axis[1] * 5.0,
                elbow_out[2] - valve_axis[2] * 5.0,
            ],
            "axis": valve_axis,
            "operation": "cut",
            "targets": [stub_flg],
        }),
    )?;
    let stub_gsk = format!("{bname}_密封垫片");
    cmd(
        "solid.cylinder",
        json!({
            "radius": gsk_r_out,
            "height": gsk_t + 1.2,
            "base": [
                elbow_out[0] + valve_axis[0] * (flg_t - 0.6),
                elbow_out[1] + valve_axis[1] * (flg_t - 0.6),
                elbow_out[2] + valve_axis[2] * (flg_t - 0.6),
            ],
            "axis": valve_axis,
            "operation": "new",
            "body_name": stub_gsk,
        }),
    )?;
    cmd(
        "solid.cylinder",
        json!({
            "radius": gsk_r_in.max(4.0),
            "height": gsk_t + 4.0,
            "base": [
                elbow_out[0] + valve_axis[0] * (flg_t - 2.0),
                elbow_out[1] + valve_axis[1] * (flg_t - 2.0),
                elbow_out[2] + valve_axis[2] * (flg_t - 2.0),
            ],
            "axis": valve_axis,
            "operation": "cut",
            "targets": [stub_gsk],
        }),
    )?;
    let valve_base = [
        elbow_out[0] + valve_axis[0] * (flg_t + gsk_t),
        elbow_out[1] + valve_axis[1] * (flg_t + gsk_t),
        elbow_out[2] + valve_axis[2] * (flg_t + gsk_t),
    ];
    let pair_thk = flg_t * 2.0 + gsk_t;
    Ok(MountNozzleStub {
        valve_base,
        pair_base: elbow_out,
        pair_thk,
        stub_offset: flg_t + gsk_t,
        valve_axis,
        valve_u,
        valve_v,
        is_elbow: true,
        elbow_reach: reach,
        elbow_bend_r: bend_r,
        tools: vec![stub_gsk, stub_flg, elbow_b, stub_pipe],
    })
}

/// 为直接挂在容器壳体上的安全附件构建容器侧短接管与配对标准法兰（含金属缠绕垫片桥接），
/// 将设备底法兰抬离筒壁 ≥ 75 mm，避免下侧螺母埋进筒壁、保证螺栓扳手装拆空间。
#[allow(clippy::too_many_arguments)]
fn build_mount_nozzle_stub(
    bname: &str,
    mount_base: [f64; 3],
    d: [f64; 3],
    u: [f64; 3],
    v: [f64; 3],
    pipe_r: f64,
    flg_std: &catalog::FlangeDims,
    gsk_r_out: f64,
    gsk_r_in: f64,
) -> Result<MountNozzleStub, PluginError> {
    let flg_r = flg_std.od_mm * 0.5;
    let flg_t = flg_std.thickness_mm.max(14.0);
    let gsk_t = 4.5;
    let stub_h = (flg_t * 2.5 + 75.0).clamp(110.0, 145.0);
    let pt_m = |dist: f64| {
        [
            mount_base[0] + d[0] * dist,
            mount_base[1] + d[1] * dist,
            mount_base[2] + d[2] * dist,
        ]
    };
    let stub_pipe = format!("{bname}_接管短节");
    cmd(
        "solid.cylinder",
        json!({
            "radius": pipe_r,
            "height": stub_h - flg_t + 8.0,
            "base": pt_m(-6.0),
            "axis": d,
            "operation": "new",
            "body_name": stub_pipe,
        }),
    )?;
    let stub_flg = format!("{bname}_配对法兰");
    cmd(
        "solid.cylinder",
        json!({
            "radius": flg_r,
            "height": flg_t,
            "base": pt_m(stub_h - flg_t),
            "axis": d,
            "operation": "new",
            "body_name": stub_flg,
        }),
    )?;
    // 垫片环上下各搭接 0.6 mm，确保与配对法兰和设备底法兰合并为单连通实体
    let stub_gsk = format!("{bname}_密封垫片");
    cmd(
        "solid.cylinder",
        json!({
            "radius": gsk_r_out,
            "height": gsk_t + 1.2,
            "base": pt_m(stub_h - 0.6),
            "axis": d,
            "operation": "new",
            "body_name": stub_gsk,
        }),
    )?;
    cmd(
        "solid.cylinder",
        json!({
            "radius": gsk_r_in.max(4.0),
            "height": gsk_t + 4.0,
            "base": pt_m(stub_h - 2.0),
            "axis": d,
            "operation": "cut",
            "targets": [stub_gsk],
        }),
    )?;
    let valve_base = pt_m(stub_h + gsk_t);
    let pair_base = pt_m(stub_h - flg_t);
    let pair_thk = flg_t * 2.0 + gsk_t;
    Ok(MountNozzleStub {
        valve_base,
        pair_base,
        pair_thk,
        stub_offset: stub_h + gsk_t,
        valve_axis: d,
        valve_u: u,
        valve_v: v,
        is_elbow: false,
        elbow_reach: 0.0,
        elbow_bend_r: 0.0,
        // 按自上而下依次物理接触顺序排列（stub_gsk 接 valve_base → stub_flg → stub_pipe），保证 Combine 全程单连通无警告
        tools: vec![stub_gsk, stub_flg, stub_pipe],
    })
}

pub(super) fn build_safety_valve(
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

    let dn = input.dn.unwrap_or(50.0).round() as u32;
    let pn = input.pn_bar.unwrap_or(16);
    let sv = crate::standards::data::fittings_safety_data::find_safety_valve(dn, pn).ok_or_else(|| {
        invalid(
            "dn",
            format!("GB/T 12243-2021 未找到 DN{dn} PN{pn} 弹簧安全阀"),
        )
    })?;
    control::progress(
        0.2,
        &format!(
            "创建弹簧安全阀 {id}：{} DN{}×DN{}",
            sv.standard, sv.inlet_dn_mm, sv.outlet_dn_mm
        ),
    );
    let (_cid, cname, bname) = create_component(&format!("SAFETY_VALVE_DN{}", sv.inlet_dn_mm))?;
    let in_dn = sv.inlet_dn_mm as f64;
    let out_dn = sv.outlet_dn_mm as f64;
    let pn_str = format!("PN{}", sv.pn_bar);
    let in_pipe_od = catalog::pipe_od(in_dn, "A").unwrap_or((in_dn + 8.0).max(20.0));
    let out_pipe_od = catalog::pipe_od(out_dn, "A").unwrap_or((out_dn + 8.0).max(25.0));
    let flg_in_std = catalog::flange_dims_by_type("HG/T 20592-2009", "WN", &pn_str, in_dn, in_pipe_od);
    let flg_out_std = catalog::flange_dims_by_type("HG/T 20592-2009", "WN", "PN16", out_dn, out_pipe_od);
    let in_r = in_pipe_od * 0.5;
    let out_r = out_pipe_od * 0.5;
    let in_bore_r = (in_r - 4.0).max(in_dn * 0.42).max(6.0);
    let out_bore_r = (out_r - 4.0).max(out_dn * 0.42).max(8.0);
    let gsk_in = catalog::pn_gasket_dims(&pn_str, in_dn);
    let gsk_in_out = gsk_in.map(|g| g.d4_mm * 0.5).unwrap_or(flg_in_std.rf_od_mm * 0.5);
    let gsk_in_in = gsk_in.map(|g| g.d1_mm * 0.5).unwrap_or(in_bore_r);
    let stub = if preview {
        MountNozzleStub {
            valve_base: mount_base,
            pair_base: mount_base,
            pair_thk: flg_in_std.thickness_mm,
            stub_offset: 0.0,
            valve_axis: d,
            valve_u: u,
            valve_v: v,
            is_elbow: false,
            elbow_reach: 0.0,
            elbow_bend_r: 0.0,
            tools: Vec::new(),
        }
    } else if ctx.is_vertical && !ctx.is_head {
        build_vertical_elbow_stub(
            &bname,
            mount_base,
            d,
            in_r,
            &flg_in_std,
            gsk_in_out,
            gsk_in_in,
        )?
    } else {
        build_mount_nozzle_stub(
            &bname,
            mount_base,
            d,
            u,
            v,
            in_r,
            &flg_in_std,
            gsk_in_out,
            gsk_in_in,
        )?
    };
    let radial_d = d;
    let (valve_base, pair_base, pair_thk, stub_offset, d, u, v, stub_tools) = (
        stub.valve_base,
        stub.pair_base,
        stub.pair_thk,
        stub.stub_offset,
        stub.valve_axis,
        stub.valve_u,
        stub.valve_v,
        stub.tools,
    );
    let pt = |dist: f64| {
        [
            valve_base[0] + d[0] * dist,
            valve_base[1] + d[1] * dist,
            valve_base[2] + d[2] * dist,
        ]
    };
    // GB/T 12243-2021 / JB/T 2203：铸造膨大阀体腔（腔径 > 出口管径，避免粗出口管鼓穿细入口管）
    let body_r = (out_r * 1.18).max(in_r * 1.55);
    let neck_up_r = (in_r * 1.38).max(out_r * 0.85);
    let body_bot_z = (sv.inlet_to_center_mm - out_r * 0.72).max(flg_in_std.thickness_mm + 24.0);
    let body_top_z = sv.inlet_to_center_mm + out_r * 1.05;
    let mid_z = body_top_z + 24.0;
    let mid_flg_t = 22.0;
    // 入口颈 + 铸造下阀体主轴芯（延伸至中法兰，保证全件连续骨架）
    cmd(
        "solid.cylinder",
        json!({
            "radius": in_r,
            "height": mid_z + 6.0,
            "base": valve_base,
            "axis": d,
            "operation": "new",
            "body_name": bname,
        }),
    )?;
    if !preview {
        let flg_in_t = flg_in_std.thickness_mm.max(14.0);
        let flg_in = format!("{bname}_入口法兰");
        cmd(
            "solid.cylinder",
            json!({
                "radius": flg_in_std.od_mm * 0.5,
                "height": flg_in_t,
                "base": valve_base,
                "axis": d,
                "operation": "new",
                "body_name": flg_in,
            }),
        )?;
        // 入口法兰锥颈过渡
        if flg_in_std.hub_od_mm > in_pipe_od + 0.5 {
            cmd(
                "solid.cone",
                json!({
                    "radius": flg_in_std.hub_od_mm * 0.5,
                    "top_radius": in_r,
                    "height": flg_in_std.hub_height_mm.min(sv.inlet_to_center_mm * 0.55),
                    "base": pt(flg_in_t - 0.5),
                    "axis": d,
                    "operation": "join",
                    "targets": [flg_in],
                }),
            )?;
        }
        // 铸造膨大阀体腔（下锥扩 + 主阀腔圆柱 + 上锥收颈至中法兰下表面）
        let lower_cone_h = (body_bot_z - (flg_in_t + 10.0)).clamp(14.0, 28.0);
        let body_cone_b = format!("{bname}_阀体下锥");
        cmd(
            "solid.cone",
            json!({
                "radius": in_r,
                "top_radius": body_r,
                "height": lower_cone_h + 2.0,
                "base": pt(body_bot_z - lower_cone_h),
                "axis": d,
                "operation": "new",
                "body_name": body_cone_b,
            }),
        )?;
        let valve_body = format!("{bname}_阀体");
        cmd(
            "solid.cylinder",
            json!({
                "radius": body_r,
                "height": (body_top_z - body_bot_z).max(40.0) + 2.0,
                "base": pt(body_bot_z - 1.0),
                "axis": d,
                "operation": "new",
                "body_name": valve_body,
            }),
        )?;
        let body_cone_t = format!("{bname}_阀体上锥");
        cmd(
            "solid.cone",
            json!({
                "radius": body_r,
                "top_radius": neck_up_r,
                "height": (mid_z - body_top_z) + 4.0,
                "base": pt(body_top_z - 1.0),
                "axis": d,
                "operation": "new",
                "body_name": body_cone_t,
            }),
        )?;
        // GB/T 12243-2021 下阀体与上弹簧阀盖标准中法兰（留足下方螺母扳手净距）
        let mid_flg_r = (neck_up_r * 1.56).max(neck_up_r + 24.0);
        let mid_flg = format!("{bname}_中法兰");
        cmd(
            "solid.cylinder",
            json!({
                "radius": mid_flg_r,
                "height": mid_flg_t,
                "base": pt(mid_z),
                "axis": d,
                "operation": "new",
                "body_name": mid_flg,
            }),
        )?;
        // 上弹簧阀盖（底锥颈过渡 + 封闭式弹簧罩筒 + 顶锥肩 + 六角调节锁紧螺母 + 阶梯铅封保护帽，无穿心铁棒）
        let bonnet_r = (in_r * 1.30).max(36.0);
        let bonnet_base_z = mid_z + mid_flg_t - 2.0;
        let bonnet_h = (sv.inlet_to_center_mm * 1.32).max(145.0);
        let bonnet_neck = format!("{bname}_阀盖颈");
        cmd(
            "solid.cone",
            json!({
                "radius": neck_up_r,
                "top_radius": bonnet_r,
                "height": 26.0,
                "base": pt(bonnet_base_z),
                "axis": d,
                "operation": "new",
                "body_name": bonnet_neck,
            }),
        )?;
        let bonnet = format!("{bname}_弹簧阀盖");
        cmd(
            "solid.cylinder",
            json!({
                "radius": bonnet_r,
                "height": bonnet_h,
                "base": pt(bonnet_base_z),
                "axis": d,
                "operation": "new",
                "body_name": bonnet,
            }),
        )?;
        // 阀盖内腔（弹簧室），保留顶部 20 mm 壁厚，底部下延 2 mm 与阀腔贯通防止封闭空腔
        cmd(
            "solid.cylinder",
            json!({
                "radius": (bonnet_r - 7.5).max(in_r * 0.96),
                "height": bonnet_h - 17.0,
                "base": pt(bonnet_base_z - 2.0),
                "axis": d,
                "operation": "cut",
                "targets": [bonnet],
            }),
        )?;
        // 顶锥肩过渡 + 六角锁紧调节螺母 + 阶梯封闭式铅封保护帽（GB/T 12243 A42Y 标准外型）
        let top_z0 = bonnet_base_z + bonnet_h - 1.0;
        let shld_h = 16.0;
        let cap_r = (bonnet_r * 0.56).clamp(16.0, 34.0);
        let top_shld = format!("{bname}_顶肩");
        cmd(
            "solid.cone",
            json!({
                "radius": bonnet_r,
                "top_radius": cap_r * 1.28,
                "height": shld_h,
                "base": pt(top_z0),
                "axis": d,
                "operation": "new",
                "body_name": top_shld,
            }),
        )?;
        // 六角调节锁紧螺母（沿 d 拉伸的正六边形法兰环）
        let hex_h = 14.0;
        let hex_r = cap_r * 1.24;
        let sk_hex = format!("草图_安全阀六角_{}", id);
        let hex_z = top_z0 + shld_h - 1.0;
        cmd(
            "sketch.create",
            json!({
                "plane": {
                    "origin": pt(hex_z),
                    "x_dir": u,
                    "y_dir": v,
                },
                "name": sk_hex,
            }),
        )?;
        let hex_pts: Vec<[f64; 2]> = (0..6)
            .map(|k| {
                let a = (k as f64) * PI / 3.0;
                [hex_r * a.cos(), hex_r * a.sin()]
            })
            .collect();
        cmd("sketch.line", json!({ "points": hex_pts, "closed": true }))?;
        let lock_nut = format!("{bname}_锁紧螺母");
        cmd(
            "solid.extrude",
            json!({
                "sketch": sk_hex,
                "distance": hex_h,
                "direction": "positive",
                "operation": "new",
                "body_name": lock_nut,
            }),
        )?;
        // 封闭式铅封保护帽（阶梯顶盖）
        let cap_h = (in_r * 1.05).clamp(28.0, 48.0);
        let cap_z = hex_z + hex_h - 1.0;
        let cap_b = format!("{bname}_保护罩");
        cmd(
            "solid.cylinder",
            json!({
                "radius": cap_r,
                "height": cap_h,
                "base": pt(cap_z),
                "axis": d,
                "operation": "new",
                "body_name": cap_b,
            }),
        )?;
        let cap_top = format!("{bname}_罩顶");
        cmd(
            "solid.cone",
            json!({
                "radius": cap_r,
                "top_radius": cap_r * 0.72,
                "height": 8.0,
                "base": pt(cap_z + cap_h - 1.0),
                "axis": d,
                "operation": "new",
                "body_name": cap_top,
            }),
        )?;
        // 阀座、阀瓣、阀杆、下弹簧座盘、弹簧（逐级重叠 ≥ 2 mm 确保单连通零警告）
        let seat = format!("{bname}_阀座");
        cmd(
            "solid.cylinder",
            json!({ "radius": in_r * 0.92, "height": 14.0, "base": pt(sv.inlet_to_center_mm - 10.0), "axis": d, "operation": "new", "body_name": seat }),
        )?;
        let disc = format!("{bname}_阀瓣");
        cmd(
            "solid.cylinder",
            json!({ "radius": in_r * 0.80, "height": 10.0, "base": pt(sv.inlet_to_center_mm + 1.0), "axis": d, "operation": "new", "body_name": disc }),
        )?;
        let stem = format!("{bname}_阀杆");
        cmd(
            "solid.cylinder",
            json!({ "radius": 6.0, "height": (bonnet_base_z - sv.inlet_to_center_mm) + bonnet_h * 0.72, "base": pt(sv.inlet_to_center_mm + 8.0), "axis": d, "operation": "new", "body_name": stem }),
        )?;
        let sp_seat = format!("{bname}_弹簧座");
        cmd(
            "solid.cylinder",
            json!({ "radius": in_r * 0.94, "height": 10.0, "base": pt(bonnet_base_z - 2.0), "axis": d, "operation": "new", "body_name": sp_seat }),
        )?;
        let spring = format!("{bname}_弹簧");
        cmd(
            "solid.coil",
            json!({
                "diameter": in_r * 1.42,
                "height": bonnet_h * 0.58,
                "revolutions": 6.0,
                "section_size": (in_r * 0.18).max(5.0),
                "base": pt(bonnet_base_z + 5.0),
                "axis": d,
                "start_angle": 0.0,
                "operation": "new",
                "body_name": spring,
            }),
        )?;
        // 侧出口管 + 国标单侧排放法兰（沿 u 方向，含 RF 密封突面与光螺栓孔，不挂孤立配对螺栓螺母）
        let c_pt = pt(sv.inlet_to_center_mm);
        let out_pipe = format!("{bname}_出口管");
        cmd(
            "solid.cylinder",
            json!({ "radius": out_r, "height": sv.outlet_to_center_mm, "base": c_pt, "axis": u, "operation": "new", "body_name": out_pipe }),
        )?;
        let out_end = [
            c_pt[0] + u[0] * (sv.outlet_to_center_mm - flg_out_std.thickness_mm),
            c_pt[1] + u[1] * (sv.outlet_to_center_mm - flg_out_std.thickness_mm),
            c_pt[2] + u[2] * (sv.outlet_to_center_mm - flg_out_std.thickness_mm),
        ];
        let flg_out = format!("{bname}_出口法兰");
        cmd(
            "solid.cylinder",
            json!({ "radius": flg_out_std.od_mm * 0.5, "height": flg_out_std.thickness_mm, "base": out_end, "axis": u, "operation": "new", "body_name": flg_out }),
        )?;
        let out_face_pt = [
            c_pt[0] + u[0] * (sv.outlet_to_center_mm - 0.2),
            c_pt[1] + u[1] * (sv.outlet_to_center_mm - 0.2),
            c_pt[2] + u[2] * (sv.outlet_to_center_mm - 0.2),
        ];
        annular_ring_op(
            &flg_out,
            "出口突面",
            out_face_pt,
            u,
            out_bore_r,
            flg_out_std.rf_od_mm * 0.5,
            flg_out_std.rf_height_mm + 0.2,
            "join",
        )?;
        let mut sv_tools = vec![
            flg_in,
            body_cone_b,
            valve_body,
            body_cone_t,
            mid_flg,
            bonnet_neck,
            bonnet,
            top_shld,
            lock_nut,
            cap_b,
            cap_top,
            out_pipe,
            flg_out,
            seat,
            disc,
            stem,
            sp_seat,
            spring,
        ];
        sv_tools.extend(stub_tools);
        cmd(
            "solid.combine",
            json!({
                "target": bname,
                "tools": sv_tools,
                "operation": "join",
                "keep_tools": false,
            }),
        )?;
        // 入口通道（弯头模式分两段切除水平短管与竖直出口；直装模式单段贯通）
        if stub.is_elbow {
            cmd(
                "solid.cylinder",
                json!({
                    "radius": in_bore_r,
                    "height": stub.elbow_reach + 10.0,
                    "base": [
                        mount_base[0] - radial_d[0] * 8.0,
                        mount_base[1] - radial_d[1] * 8.0,
                        mount_base[2] - radial_d[2] * 8.0,
                    ],
                    "axis": radial_d,
                    "operation": "cut",
                    "targets": [bname],
                }),
            )?;
            cmd(
                "solid.cylinder",
                json!({
                    "radius": in_bore_r,
                    "height": stub_offset + sv.inlet_to_center_mm + stub.elbow_bend_r + 16.0,
                    "base": [
                        pair_base[0] - d[0] * 2.0,
                        pair_base[1] - d[1] * 2.0,
                        pair_base[2] - d[2] * 2.0,
                    ],
                    "axis": d,
                    "operation": "cut",
                    "targets": [bname],
                }),
            )?;
        } else {
            cmd(
                "solid.cylinder",
                json!({
                    "radius": in_bore_r,
                    "height": stub_offset + sv.inlet_to_center_mm + 16.0,
                    "base": [
                        mount_base[0] - d[0] * 8.0,
                        mount_base[1] - d[1] * 8.0,
                        mount_base[2] - d[2] * 8.0,
                    ],
                    "axis": d,
                    "operation": "cut",
                    "targets": [bname],
                }),
            )?;
        }
        cmd(
            "solid.cylinder",
            json!({
                "radius": out_bore_r,
                "height": sv.outlet_to_center_mm + 8.0,
                "base": [
                    c_pt[0] - u[0] * 2.0,
                    c_pt[1] - u[1] * 2.0,
                    c_pt[2] - u[2] * 2.0,
                ],
                "axis": u,
                "operation": "cut",
                "targets": [bname],
            }),
        )?;
        // 入口配对双法兰螺栓孔 + 双螺母紧固件（下侧螺母悬空在短接管外，绝不埋入筒壁）
        let in_n = flg_in_std.bolt_count.max(4) as usize;
        let in_bc = flg_in_std.bolt_circle_mm * 0.5;
        let in_hr = flg_in_std.bolt_hole_mm * 0.5;
        let in_bd = ((in_hr * 2.0 - 2.0).round()).clamp(10.0, 48.0);
        let (_, in_nh) = hex_nut_dims_mm(in_bd);
        let (_, in_wt) = washer_dims_mm(in_bd);
        cut_bolt_ring(&bname, "入口法兰", pair_base, d, u, v, in_bc, in_hr, in_n, pair_thk)?;
        let f_in = add_stud_hex_nuts_ring(
            &bname,
            "入口法兰",
            pair_base,
            d,
            u,
            v,
            in_bc,
            in_bd,
            -(in_wt + in_nh + 6.0),
            pair_thk + 2.0 * (in_wt + in_nh + 6.0),
            &[-(in_wt + in_nh), pair_thk + in_wt],
            &[-in_wt, pair_thk],
            in_n as u32,
            true,
        )?;
        append_sub_bodies(params, f_in);
        // 中法兰 6~8 颗标准紧固螺栓 + 双螺母
        let mid_n = if in_dn >= 80.0 { 8 } else { 6 };
        let mid_bc = (mid_flg_r - 12.0).max(neck_up_r + 10.0);
        let mid_bd = if in_dn >= 80.0 { 12.0 } else { 10.0 };
        let (_, mid_nh) = hex_nut_dims_mm(mid_bd);
        let (_, mid_wt) = washer_dims_mm(mid_bd);
        cut_bolt_ring(
            &bname,
            "中法兰",
            pt(mid_z),
            d,
            u,
            v,
            mid_bc,
            mid_bd * 0.5 + 1.0,
            mid_n,
            mid_flg_t,
        )?;
        let f_mid = add_stud_hex_nuts_ring(
            &bname,
            "中法兰",
            pt(mid_z),
            d,
            u,
            v,
            mid_bc,
            mid_bd,
            -(mid_wt + mid_nh + 4.0),
            mid_flg_t + 2.0 * (mid_wt + mid_nh + 4.0),
            &[-(mid_wt + mid_nh), mid_flg_t + mid_wt],
            &[-mid_wt, mid_flg_t],
            mid_n as u32,
            true,
        )?;
        append_sub_bodies(params, f_mid);
        // 侧出口单法兰仅钻光螺栓孔（待现场接排空管配对），不凭空挂孤立螺柱螺母
        cut_bolt_ring(
            &bname,
            "出口法兰",
            out_end,
            u,
            d,
            v,
            flg_out_std.bolt_circle_mm * 0.5,
            flg_out_std.bolt_hole_mm * 0.5,
            flg_out_std.bolt_count.max(4) as usize,
            flg_out_std.thickness_mm,
        )?;
    }
    params.insert("standard".into(), json!(sv.standard));
    params.insert("dn".into(), json!(sv.inlet_dn_mm));
    params.insert("outlet_dn_mm".into(), json!(sv.outlet_dn_mm));
    params.insert("pn_bar".into(), json!(sv.pn_bar));
    params.insert("mass_kg".into(), json!(sv.unit_weight_kg));
    Ok((
        cname,
        bname,
        format!(
            "{} DN{}×{} PN{}",
            sv.standard, sv.inlet_dn_mm, sv.outlet_dn_mm, sv.pn_bar
        ),
    ))
}

pub(super) fn build_breather_or_arrestor(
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

    let is_br = ctx.atype == "breather_valve";
    let dkind = if is_br { "BREATHER" } else { "ARRESTOR" };
    let dn = input.dn.unwrap_or(100.0).round() as u32;
    let rec = crate::standards::data::fittings_safety_data::find_breather_arrestor(dkind, dn)
        .ok_or_else(|| invalid("dn", format!("未找到 DN{dn} 规格")))?;
    let label = if is_br { "呼吸阀" } else { "阻火器" };
    control::progress(
        0.2,
        &format!("创建{label} {id}：{} DN{}", rec.standard, rec.dn_mm),
    );
    let (_cid, cname, bname) = create_component(&format!("{dkind}_DN{}", rec.dn_mm))?;
    let rec_dn = rec.dn_mm as f64;
    let pipe_od = catalog::pipe_od(rec_dn, "A").unwrap_or((rec_dn + 8.0).max(20.0));
    let flg_std = catalog::flange_dims_by_type("HG/T 20592-2009", "PL", "PN10", rec_dn, pipe_od);
    let flg_r = flg_std.od_mm * 0.5;
    let flg_t = flg_std.thickness_mm.max(14.0);
    let pipe_r = pipe_od * 0.5;
    let bore_r = (pipe_r - 4.0).max(rec_dn * 0.42).max(8.0);
    let gsk = catalog::pn_gasket_dims("PN10", rec_dn);
    let g_out = gsk.map(|g| g.d4_mm * 0.5).unwrap_or(flg_std.rf_od_mm * 0.5);
    let g_in = gsk.map(|g| g.d1_mm * 0.5).unwrap_or(bore_r);
    let stub = if preview {
        MountNozzleStub {
            valve_base: mount_base,
            pair_base: mount_base,
            pair_thk: flg_t,
            stub_offset: 0.0,
            valve_axis: d,
            valve_u: u,
            valve_v: v,
            is_elbow: false,
            elbow_reach: 0.0,
            elbow_bend_r: 0.0,
            tools: Vec::new(),
        }
    } else if ctx.is_vertical && !ctx.is_head {
        build_vertical_elbow_stub(&bname, mount_base, d, pipe_r, &flg_std, g_out, g_in)?
    } else {
        build_mount_nozzle_stub(&bname, mount_base, d, u, v, pipe_r, &flg_std, g_out, g_in)?
    };
    let radial_d = d;
    let (valve_base, pair_base, pair_thk, stub_offset, d, u, v, stub_tools) = (
        stub.valve_base,
        stub.pair_base,
        stub.pair_thk,
        stub.stub_offset,
        stub.valve_axis,
        stub.valve_u,
        stub.valve_v,
        stub.tools,
    );
    let pt = |dist: f64| {
        [
            valve_base[0] + d[0] * dist,
            valve_base[1] + d[1] * dist,
            valve_base[2] + d[2] * dist,
        ]
    };
    // 底部国标管法兰（HG/T 20592 PN10 PL，坐落于容器短接管配对法兰之上）
    cmd(
        "solid.cylinder",
        json!({ "radius": flg_r, "height": flg_t, "base": valve_base, "axis": d, "operation": "new", "body_name": bname }),
    )?;
    if !preview {
        let mut tools = stub_tools;
        let mut mid_arrestor_ring: Option<(f64, f64, f64)> = None;
        if is_br {
            // SY/T 0511.1-2010 呼吸阀：
            // 1) 底法兰上方 DN 短颈缩口（避开螺栓孔圆，确保扳手装拆空间）；
            // 2) 锥形扩口过渡 + 阀盘主腔圆筒；
            // 3) 排气环隙 + 4 根立柱支脚 + 顶部锥形防雨伞罩。
            let cone_h = (rec.outer_dia_mm * 0.15).clamp(32.0, 68.0);
            let gap_h = (rec.outer_dia_mm * 0.12).clamp(28.0, 50.0);
            let neck_h = (rec.total_height_mm * 0.22).clamp(48.0, 82.0);
            let trans_h = (rec.total_height_mm * 0.10).clamp(24.0, 40.0);
            let body_r = (rec.outer_dia_mm * 0.36).max(pipe_r * 1.25);
            let cap_base_z = (rec.total_height_mm - cone_h).max(flg_t + neck_h + trans_h + gap_h + 45.0);
            let body_top_z = cap_base_z - gap_h;
            let body_start_z = flg_t + neck_h + trans_h;
            let body_h = (body_top_z - body_start_z).max(40.0);

            let neck = format!("{bname}_颈管");
            cmd(
                "solid.cylinder",
                json!({
                    "radius": pipe_r,
                    "height": neck_h + 4.0,
                    "base": pt(flg_t - 2.0),
                    "axis": d,
                    "operation": "new",
                    "body_name": neck,
                }),
            )?;
            tools.push(neck);

            let trans = format!("{bname}_过渡段");
            cmd(
                "solid.cone",
                json!({
                    "radius": pipe_r,
                    "top_radius": body_r,
                    "height": trans_h + 2.0,
                    "base": pt(flg_t + neck_h - 1.0),
                    "axis": d,
                    "operation": "new",
                    "body_name": trans,
                }),
            )?;
            tools.push(trans);

            let vb = format!("{bname}_阀壳");
            cmd(
                "solid.cylinder",
                json!({
                    "radius": body_r,
                    "height": body_h + 2.0,
                    "base": pt(body_start_z - 2.0),
                    "axis": d,
                    "operation": "new",
                    "body_name": vb,
                }),
            )?;
            tools.push(vb);

            // 4 根排气环隙防雨罩支撑立柱（均布于 0.82 * body_r 圆周，上下各搭接 8 mm 确保单连通）
            let post_r_ring = (body_r * 0.82).max(pipe_r + 6.0);
            for k in 0..4 {
                let ang = (k as f64) * PI * 0.5 + PI * 0.25;
                let pb = format!("{bname}_导柱{k}");
                let p_base = pt(body_top_z - 8.0);
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": 5.5,
                        "height": gap_h + 18.0,
                        "base": [
                            p_base[0] + (ang.cos() * u[0] + ang.sin() * v[0]) * post_r_ring,
                            p_base[1] + (ang.cos() * u[1] + ang.sin() * v[1]) * post_r_ring,
                            p_base[2] + (ang.cos() * u[2] + ang.sin() * v[2]) * post_r_ring,
                        ],
                        "axis": d,
                        "operation": "new",
                        "body_name": pb,
                    }),
                )?;
                tools.push(pb);
            }

            let cap = format!("{bname}_防雨帽");
            cmd(
                "solid.cone",
                json!({
                    "radius": rec.outer_dia_mm * 0.5,
                    "top_radius": rec.outer_dia_mm * 0.10,
                    "height": cone_h,
                    "base": pt(cap_base_z),
                    "axis": d,
                    "operation": "new",
                    "body_name": cap,
                }),
            )?;
            tools.push(cap);
        } else {
            // GB 5908-2024 阻火器：
            // 下短颈 + 锥扩段 + 扩大波纹阻火芯盒（带中腰双片对夹法兰与紧固螺栓阵列）+ 锥缩段 + 上短颈 + 顶法兰
            let core_r = rec.outer_dia_mm * 0.5;
            let total_mid_h = (rec.total_height_mm - 2.0 * flg_t).max(110.0);
            let neck_h = (total_mid_h * 0.15).clamp(24.0, 44.0);
            let cone_h = (total_mid_h * 0.14).clamp(20.0, 38.0);
            let core_start_z = flg_t + neck_h + cone_h;
            let core_end_z = rec.total_height_mm - flg_t - neck_h - cone_h;
            let core_h = (core_end_z - core_start_z).max(36.0);

            let bot_neck = format!("{bname}_下颈管");
            cmd(
                "solid.cylinder",
                json!({
                    "radius": pipe_r,
                    "height": neck_h + 4.0,
                    "base": pt(flg_t - 2.0),
                    "axis": d,
                    "operation": "new",
                    "body_name": bot_neck,
                }),
            )?;
            tools.push(bot_neck);

            let bot_cone = format!("{bname}_下锥壳");
            cmd(
                "solid.cone",
                json!({
                    "radius": pipe_r,
                    "top_radius": core_r,
                    "height": cone_h + 2.0,
                    "base": pt(flg_t + neck_h - 1.0),
                    "axis": d,
                    "operation": "new",
                    "body_name": bot_cone,
                }),
            )?;
            tools.push(bot_cone);

            let core = format!("{bname}_阻火芯");
            cmd(
                "solid.cylinder",
                json!({
                    "radius": core_r,
                    "height": core_h + 2.0,
                    "base": pt(core_start_z - 1.0),
                    "axis": d,
                    "operation": "new",
                    "body_name": core,
                }),
            )?;
            tools.push(core);

            // 阻火芯壳中部双法兰对夹凸缘环（后续补钻孔与 8~12 颗紧固螺栓）
            let mid_ring_t = 24.0;
            let mid_ring_r = core_r + 22.0;
            let mid_ring_z = core_start_z + core_h * 0.5 - mid_ring_t * 0.5;
            let mid_ring = format!("{bname}_中法兰环");
            cmd(
                "solid.cylinder",
                json!({
                    "radius": mid_ring_r,
                    "height": mid_ring_t,
                    "base": pt(mid_ring_z),
                    "axis": d,
                    "operation": "new",
                    "body_name": mid_ring,
                }),
            )?;
            tools.push(mid_ring);
            mid_arrestor_ring = Some((mid_ring_z, mid_ring_t, mid_ring_r));

            let top_cone = format!("{bname}_上锥壳");
            cmd(
                "solid.cone",
                json!({
                    "radius": core_r,
                    "top_radius": pipe_r,
                    "height": cone_h + 2.0,
                    "base": pt(core_end_z - 1.0),
                    "axis": d,
                    "operation": "new",
                    "body_name": top_cone,
                }),
            )?;
            tools.push(top_cone);

            let top_neck = format!("{bname}_上颈管");
            cmd(
                "solid.cylinder",
                json!({
                    "radius": pipe_r,
                    "height": neck_h + 4.0,
                    "base": pt(rec.total_height_mm - flg_t - neck_h - 2.0),
                    "axis": d,
                    "operation": "new",
                    "body_name": top_neck,
                }),
            )?;
            tools.push(top_neck);

            let top_f = format!("{bname}_上法兰");
            cmd(
                "solid.cylinder",
                json!({ "radius": flg_r, "height": flg_t, "base": pt(rec.total_height_mm - flg_t), "axis": d, "operation": "new", "body_name": top_f }),
            )?;
            tools.push(top_f);
        }
        cmd(
            "solid.combine",
            json!({
                "target": bname,
                "tools": tools,
                "operation": "join",
                "keep_tools": false,
            }),
        )?;
        // 贯通气体流道（呼吸阀保留顶部罩壳不穿顶，阻火器全通；立式弯头模式分两段切除）
        if stub.is_elbow {
            cmd(
                "solid.cylinder",
                json!({
                    "radius": bore_r,
                    "height": stub.elbow_reach + 10.0,
                    "base": [
                        mount_base[0] - radial_d[0] * 8.0,
                        mount_base[1] - radial_d[1] * 8.0,
                        mount_base[2] - radial_d[2] * 8.0,
                    ],
                    "axis": radial_d,
                    "operation": "cut",
                    "targets": [bname],
                }),
            )?;
            let vert_cut_h = if is_br {
                stub_offset + rec.total_height_mm * 0.62
            } else {
                stub_offset + rec.total_height_mm + 16.0
            };
            cmd(
                "solid.cylinder",
                json!({
                    "radius": bore_r,
                    "height": vert_cut_h,
                    "base": [
                        pair_base[0] - d[0] * 2.0,
                        pair_base[1] - d[1] * 2.0,
                        pair_base[2] - d[2] * 2.0,
                    ],
                    "axis": d,
                    "operation": "cut",
                    "targets": [bname],
                }),
            )?;
        } else {
            let bore_cut_h = if is_br {
                stub_offset + rec.total_height_mm * 0.62
            } else {
                stub_offset + rec.total_height_mm + 16.0
            };
            cmd(
                "solid.cylinder",
                json!({
                    "radius": bore_r,
                    "height": bore_cut_h,
                    "base": [
                        mount_base[0] - d[0] * 8.0,
                        mount_base[1] - d[1] * 8.0,
                        mount_base[2] - d[2] * 8.0,
                    ],
                    "axis": d,
                    "operation": "cut",
                    "targets": [bname],
                }),
            )?;
        }
        let n_b = flg_std.bolt_count.max(4) as usize;
        let hr_b = flg_std.bolt_hole_mm * 0.5;
        let bc_r = flg_std.bolt_circle_mm * 0.5;
        let b_dia = ((hr_b * 2.0 - 2.0).round()).clamp(10.0, 48.0);
        let (_, b_nh) = hex_nut_dims_mm(b_dia);
        let (_, b_wt) = washer_dims_mm(b_dia);
        cut_bolt_ring(&bname, "底法兰", pair_base, d, u, v, bc_r, hr_b, n_b, pair_thk)?;
        let f_bot = add_stud_hex_nuts_ring(
            &bname,
            "底法兰",
            pair_base,
            d,
            u,
            v,
            bc_r,
            b_dia,
            -(b_wt + b_nh + 6.0),
            pair_thk + 2.0 * (b_wt + b_nh + 6.0),
            &[-(b_wt + b_nh), pair_thk + b_wt],
            &[-b_wt, pair_thk],
            n_b as u32,
            true,
        )?;
        append_sub_bodies(params, f_bot);
        if let Some((mz, mt, mr)) = mid_arrestor_ring {
            let mid_n = if rec_dn >= 100.0 { 12 } else { 8 };
            let mid_bc = mr - 11.0;
            let mid_bd = 12.0;
            let (_, m_nh) = hex_nut_dims_mm(mid_bd);
            let (_, m_wt) = washer_dims_mm(mid_bd);
            cut_bolt_ring(
                &bname,
                "中法兰",
                pt(mz),
                d,
                u,
                v,
                mid_bc,
                mid_bd * 0.5 + 1.0,
                mid_n,
                mt,
            )?;
            let f_mid = add_stud_hex_nuts_ring(
                &bname,
                "中法兰",
                pt(mz),
                d,
                u,
                v,
                mid_bc,
                mid_bd,
                -(m_wt + m_nh + 4.0),
                mt + 2.0 * (m_wt + m_nh + 4.0),
                &[-(m_wt + m_nh), mt + m_wt],
                &[-m_wt, mt],
                mid_n as u32,
                true,
            )?;
            append_sub_bodies(params, f_mid);
        }
        if !is_br {
            let top_p = pt(rec.total_height_mm - flg_t);
            cut_bolt_ring(&bname, "顶法兰", top_p, d, u, v, bc_r, hr_b, n_b, flg_t)?;
            let f_top = add_flange_fasteners_and_gasket(
                &bname,
                "顶法兰",
                top_p,
                d,
                u,
                v,
                g_out,
                g_in,
                bc_r,
                hr_b,
                n_b,
                flg_t,
            )?;
            append_sub_bodies(params, f_top);
        }
    }
    params.insert("standard".into(), json!(rec.standard));
    params.insert("dn".into(), json!(rec.dn_mm));
    params.insert("outer_dia_mm".into(), json!(rec.outer_dia_mm));
    params.insert("total_height_mm".into(), json!(rec.total_height_mm));
    params.insert("mass_kg".into(), json!(rec.unit_weight_kg));
    Ok((
        cname,
        bname,
        format!(
            "{} DN{} Ø{:.0}×H{:.0}",
            rec.standard, rec.dn_mm, rec.outer_dia_mm, rec.total_height_mm
        ),
    ))
}

/// 爆破片安全装置（GB/T 567.1-2012）：配对上下 HG/T 20592 法兰 + 夹持器（螺栓圆内对中）+ 爆破片膜片 + 铭牌耳片 + 贯通双头螺柱/垫片。
pub(super) fn build_rupture_disc(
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

    let dn = input.dn.unwrap_or(80.0).round() as u32;
    let pn = input.pn_bar.unwrap_or(16);
    let rd = crate::standards::data::fittings_safety_data::find_rupture_disc(dn, pn).ok_or_else(
        || {
            invalid(
                "dn",
                format!("GB/T 567.1-2012 未找到 DN{dn} PN{pn} 爆破片安全装置（覆盖 DN25~DN200 PN16，DN50/DN100 PN40）"),
            )
        },
    )?;
    control::progress(
        0.2,
        &format!(
            "创建爆破片安全装置 {id}：{} DN{} PN{}",
            rd.standard, rd.dn_mm, rd.pn_bar
        ),
    );
    let (_cid, cname, bname) =
        create_component(&format!("RUPTURE_DISC_DN{}_PN{}", rd.dn_mm, rd.pn_bar))?;
    let dn_f = rd.dn_mm as f64;
    let pn_str = format!("PN{}", rd.pn_bar);
    let pipe_od = catalog::pipe_od(dn_f, "A").unwrap_or((dn_f + 8.0).max(20.0));
    let flg_std = catalog::flange_dims_by_type("HG/T 20592-2009", "WN", &pn_str, dn_f, pipe_od);
    let flg_r = flg_std.od_mm * 0.5;
    let flg_t = flg_std.thickness_mm.max(14.0);
    let pipe_r = pipe_od * 0.5;
    let bore_r = (pipe_r - 4.0).max(dn_f * 0.42).max(6.0);
    let holder_h = rd.holder_height_mm;
    let total_h = 2.0 * flg_t + holder_h;
    // 容器侧短接管将下配对法兰托离筒壁 ≥ 85 mm，使贯通双头螺柱下螺母完全悬空可装拆
    let stub_h = if preview { 0.0 } else { 95.0 };
    let rd_base = [
        mount_base[0] + d[0] * stub_h,
        mount_base[1] + d[1] * stub_h,
        mount_base[2] + d[2] * stub_h,
    ];
    // 夹持器外径落在配对法兰螺栓圆内侧，按标准定心夹紧
    let holder_r = (flg_std.bolt_circle_mm * 0.5 - flg_std.bolt_hole_mm * 0.5 - 2.0)
        .max(flg_std.rf_od_mm * 0.5 + 4.0)
        .min(flg_r - 4.0);
    let pt = |dist: f64| {
        [
            rd_base[0] + d[0] * dist,
            rd_base[1] + d[1] * dist,
            rd_base[2] + d[2] * dist,
        ]
    };

    // 下配对标准法兰（容器接管端法兰）
    cmd(
        "solid.cylinder",
        json!({
            "radius": flg_r,
            "height": flg_t,
            "base": rd_base,
            "axis": d,
            "operation": "new",
            "body_name": bname,
        }),
    )?;

    if !preview {
        // 容器侧外伸短接管（自壳体外壁插入 6 mm 向上焊接到下配对法兰背面）
        let stub_pipe = format!("{bname}_接管短节");
        cmd(
            "solid.cylinder",
            json!({
                "radius": pipe_r,
                "height": stub_h + 8.0,
                "base": [
                    mount_base[0] - d[0] * 6.0,
                    mount_base[1] - d[1] * 6.0,
                    mount_base[2] - d[2] * 6.0,
                ],
                "axis": d,
                "operation": "new",
                "body_name": stub_pipe,
            }),
        )?;
        // 上下夹持器主体（高 holder_h）
        let holder = format!("{bname}_夹持器");
        cmd(
            "solid.cylinder",
            json!({
                "radius": holder_r,
                "height": holder_h + 0.4,
                "base": pt(flg_t - 0.2),
                "axis": d,
                "operation": "new",
                "body_name": holder,
            }),
        )?;

        // 夹持器流向与爆破压力标牌耳杆（沿 u 向伸出法兰外缘便于巡检读数）
        let tag_stem = format!("{bname}_铭牌柄");
        let mid_pt = pt(flg_t + holder_h * 0.5);
        let tag_start = [
            mid_pt[0] + u[0] * (holder_r - 2.0),
            mid_pt[1] + u[1] * (holder_r - 2.0),
            mid_pt[2] + u[2] * (holder_r - 2.0),
        ];
        let tag_len = (flg_r - holder_r + 22.0).max(20.0);
        cmd(
            "solid.cylinder",
            json!({
                "radius": 5.0,
                "height": tag_len,
                "base": tag_start,
                "axis": u,
                "operation": "new",
                "body_name": tag_stem,
            }),
        )?;

        // 上配对标准法兰 + 顶面 RF 突面
        let top_flg = format!("{bname}_上法兰");
        cmd(
            "solid.cylinder",
            json!({
                "radius": flg_r,
                "height": flg_t,
                "base": pt(flg_t + holder_h),
                "axis": d,
                "operation": "new",
                "body_name": top_flg,
            }),
        )?;
        annular_ring_op(
            &top_flg,
            "上法兰突面",
            pt(total_h - 0.2),
            d,
            bore_r,
            flg_std.rf_od_mm * 0.5,
            flg_std.rf_height_mm + 0.2,
            "join",
        )?;

        cmd(
            "solid.combine",
            json!({
                "target": bname,
                "tools": [stub_pipe, holder, tag_stem, top_flg],
                "operation": "join",
                "keep_tools": false,
            }),
        )?;

        // 双向切出泄放流道（下侧自短接管底端起切），在夹持器中部保留 2 mm 厚爆破片膜片
        let mem_mid = flg_t + holder_h * 0.5;
        let mem_half = 1.0;
        cmd(
            "solid.cylinder",
            json!({
                "radius": bore_r,
                "height": stub_h + (mem_mid - mem_half) + 8.0,
                "base": [
                    mount_base[0] - d[0] * 8.0,
                    mount_base[1] - d[1] * 8.0,
                    mount_base[2] - d[2] * 8.0,
                ],
                "axis": d,
                "operation": "cut",
                "targets": [bname],
            }),
        )?;
        cmd(
            "solid.cylinder",
            json!({
                "radius": bore_r,
                "height": (total_h - (mem_mid + mem_half)) + 6.0,
                "base": pt(mem_mid + mem_half),
                "axis": d,
                "operation": "cut",
                "targets": [bname],
            }),
        )?;

        // 上下配对法兰螺栓孔 + 贯通全螺纹双头螺柱/双螺母
        let n_b = flg_std.bolt_count.max(4) as usize;
        let hr_b = flg_std.bolt_hole_mm * 0.5;
        let bc_r = flg_std.bolt_circle_mm * 0.5;
        let b_dia = ((hr_b * 2.0 - 2.0).round()).clamp(10.0, 48.0);
        let (_, b_nh) = hex_nut_dims_mm(b_dia);
        let (_, b_wt) = washer_dims_mm(b_dia);
        cut_bolt_ring(&bname, "下法兰", rd_base, d, u, v, bc_r, hr_b, n_b, flg_t)?;
        cut_bolt_ring(
            &bname,
            "上法兰",
            pt(flg_t + holder_h),
            d,
            u,
            v,
            bc_r,
            hr_b,
            n_b,
            flg_t,
        )?;
        let f_rd = add_stud_hex_nuts_ring(
            &bname,
            "夹持器",
            rd_base,
            d,
            u,
            v,
            bc_r,
            b_dia,
            -(b_wt + b_nh + 6.0),
            total_h + 2.0 * (b_wt + b_nh + 6.0),
            &[-(b_wt + b_nh), total_h + b_wt],
            &[-b_wt, total_h],
            n_b as u32,
            true,
        )?;
        append_sub_bodies(params, f_rd);
    }

    params.insert("standard".into(), json!(rd.standard));
    params.insert("dn".into(), json!(rd.dn_mm));
    params.insert("pn_bar".into(), json!(rd.pn_bar));
    params.insert("holder_height_mm".into(), json!(rd.holder_height_mm));
    params.insert("total_height_mm".into(), json!(total_h));
    params.insert("mass_kg".into(), json!(rd.assembly_weight_kg));
    Ok((
        cname,
        bname,
        format!(
            "{} DN{} PN{} (H夹持={:.0})",
            rd.standard, rd.dn_mm, rd.pn_bar, rd.holder_height_mm
        ),
    ))
}

/// 按 GB/T 12459-2025 / GB/T 17395 估算标准对焊弯头默认壁厚（Sch40 量级）。
pub(crate) fn default_elbow_wall_mm(dn_mm: u32) -> f64 {
    match dn_mm {
        0..=20 => 3.0,
        21..=32 => 3.5,
        33..=50 => 4.0,
        51..=80 => 5.0,
        81..=100 => 6.0,
        101..=150 => 7.0,
        151..=200 => 8.0,
        201..=300 => 10.0,
        301..=450 => 12.0,
        451..=600 => 14.0,
        601..=900 => 16.0,
        _ => 18.0,
    }
}

/// 90° 钢制对焊弯头物理理论净重（kg）：`π·(Ro² - Ri²)·(π/2·R)·ρ`。
pub(crate) fn elbow_mass_kg(pipe_od_mm: f64, wall_mm: f64, bend_r_mm: f64, rho_kg_m3: f64) -> f64 {
    let r_o = pipe_od_mm * 0.5;
    let r_i = (r_o - wall_mm).max(0.0);
    let arc_len = 0.5 * PI * bend_r_mm;
    let vol_mm3 = PI * (r_o * r_o - r_i * r_i).max(0.0) * arc_len;
    (vol_mm3 * 1e-9 * rho_kg_m3 * 100.0).round() / 100.0
}

fn sketch_closed_circle_xz(sk_name: &str, cx: f64, r: f64) -> Result<(), PluginError> {
    cmd("sketch.create", json!({ "plane": "XZ", "name": sk_name }))?;
    cmd(
        "sketch.arc.center_point",
        json!({
            "center": [cx, 0.0],
            "start": [cx - r, 0.0],
            "end": [cx + r, 0.0],
            "clockwise": true,
        }),
    )?;
    cmd(
        "sketch.arc.center_point",
        json!({
            "center": [cx, 0.0],
            "start": [cx + r, 0.0],
            "end": [cx - r, 0.0],
            "clockwise": true,
        }),
    )?;
    Ok(())
}

/// 钢制 90° 对焊弯头（GB/T 12459-2025 表 2 长半径 1.5D / 表 5 短半径 1.0D）：
/// 解析圆环回转实体，入口端面贴合 `mount_base` 并沿 `d` 外伸，平滑转弯 90° 朝向容器轴向 `+X`（封头顶点安装时朝径向）。
pub(super) fn build_elbow(
    ctx: &AccessoryCtx<'_>,
    params: &mut Map<String, Value>,
) -> Result<(String, String, String), PluginError> {
    let input = ctx.input;
    let id = ctx.id;
    let mount_base = ctx.mount_base;
    let preview = ctx.preview;

    let dn = input.dn.unwrap_or(100.0).round() as u32;
    let spec = crate::standards::data::fittings_safety_data::find_elbow(dn).ok_or_else(|| {
        invalid(
            "dn",
            format!("GB/T 12459-2025 未找到 DN{dn} 对焊弯头（标准覆盖 DN15~DN1500）"),
        )
    })?;

    let radius_kind = input
        .elbow_radius_kind
        .as_deref()
        .unwrap_or("LR")
        .trim()
        .to_ascii_uppercase();
    if radius_kind != "LR" && radius_kind != "SR" {
        return Err(invalid(
            "elbow_radius_kind",
            "弯头曲率半径型式仅支持 LR（长半径 1.5D）或 SR（短半径 1.0D）",
        ));
    }
    let bend_r = if radius_kind == "SR" {
        if spec.short_radius_a_mm <= 0.0 {
            return Err(invalid(
                "elbow_radius_kind",
                format!(
                    "GB/T 12459-2025 表 5 中 DN{} 无短半径（1.0D）规格，请改用长半径 LR",
                    spec.dn_mm
                ),
            ));
        }
        spec.short_radius_a_mm
    } else {
        spec.long_radius_a_mm
    };

    let series = input
        .pipe_series
        .as_deref()
        .unwrap_or("A")
        .trim()
        .to_ascii_uppercase();
    if series != "A" && series != "B" {
        return Err(invalid("pipe_series", "钢管外径系列仅支持 A（I 系列）或 B（II 系列）"));
    }
    let pipe_od = if series == "B" {
        if spec.od_series_ii_mm <= 0.0 {
            return Err(invalid(
                "pipe_series",
                format!(
                    "GB/T 12459-2025 中 DN{} 无 B（II）系列外径，请改用 A（I）系列",
                    spec.dn_mm
                ),
            ));
        }
        spec.od_series_ii_mm
    } else {
        spec.od_series_i_mm
    };

    let wall_t = input
        .wall_thickness_mm
        .unwrap_or_else(|| default_elbow_wall_mm(spec.dn_mm));
    if !wall_t.is_finite() || wall_t < 1.5 || wall_t >= pipe_od * 0.4 {
        return Err(invalid(
            "wall_thickness_mm",
            format!(
                "弯头壁厚须在 1.5 ~ {:.1} mm 之间",
                (pipe_od * 0.4).max(2.0)
            ),
        ));
    }

    let r_pipe_out = pipe_od * 0.5;
    let r_pipe_in = (r_pipe_out - wall_t).max(2.0);
    control::progress(
        0.2,
        &format!(
            "创建 90° 对焊弯头 {id}：GB/T 12459-2025 DN{} {radius_kind} R={bend_r:.0}",
            spec.dn_mm
        ),
    );
    let (cid, cname, bname) =
        create_component(&format!("ELBOW_90_{}_DN{}", radius_kind, spec.dn_mm))?;

    // 1) 在 XZ 平面画外圆，绕世界 Z 轴回转 +90°：
    //    θ=0° 时端面中心在 (bend_r, 0, 0)、切向 +Y；θ=90° 时端面中心在 (0, bend_r, 0)、切向 -X。
    let sk_out = format!("草图_弯头外轮廓_{cid}");
    sketch_closed_circle_xz(&sk_out, bend_r, r_pipe_out)?;
    cmd(
        "solid.revolve",
        json!({
            "sketch": sk_out,
            "axis": { "type": "world", "axis": "Z" },
            "angle": 90.0,
            "profiles": "all",
            "operation": "new",
            "body_name": bname,
        }),
    )?;

    // 2) 非预览模式下，用略超出两端 1° 的解析圆环回转内孔布尔切除，避免端面共面残膜
    if !preview {
        let sk_in = format!("草图_弯头内孔_{cid}");
        let bore_body = format!("{bname}_内孔");
        sketch_closed_circle_xz(&sk_in, bend_r, r_pipe_in)?;
        cmd(
            "solid.revolve",
            json!({
                "sketch": sk_in,
                "axis": { "type": "world", "axis": "Z" },
                "angle": 92.0,
                "profiles": "all",
                "operation": "new",
                "body_name": bore_body,
            }),
        )?;
        cmd(
            "solid.move",
            json!({
                "bodies": [bore_body],
                "origin": [0.0, 0.0, 0.0],
                "axis": [0.0, 0.0, 1.0],
                "angle": -1.0,
            }),
        )?;
        cmd(
            "solid.combine",
            json!({
                "target": bname,
                "tools": [bore_body],
                "operation": "cut",
                "keep_tools": false,
            }),
        )?;
    }

    // 3) 刚体变换就位：
    //    先平移 (-bend_r, 0, 0) 使入口中心落于原点、入口切向 +Y、出口切向 -X；
    //    再绕 Y 轴转 180° 使出口切向翻至 +X（入口中心仍在原点、入口切向仍为 +Y）。
    cmd(
        "solid.move",
        json!({
            "bodies": [bname],
            "translate": [-bend_r, 0.0, 0.0],
        }),
    )?;
    cmd(
        "solid.move",
        json!({
            "bodies": [bname],
            "origin": [0.0, 0.0, 0.0],
            "axis": [0.0, 1.0, 0.0],
            "angle": 180.0,
        }),
    )?;

    if ctx.is_head {
        // 封头顶点：d = [±1, 0, 0]，绕 Z 轴转 ∓90° 使入口切向 +Y 对齐 ±X，再绕 X 轴按方位角定出口方向
        let z_ang = if ctx.d[0] >= 0.0 { -90.0 } else { 90.0 };
        cmd(
            "solid.move",
            json!({
                "bodies": [bname],
                "origin": [0.0, 0.0, 0.0],
                "axis": [0.0, 0.0, 1.0],
                "angle": z_ang,
            }),
        )?;
    }
    if input.angle_deg.abs() > 1e-6 {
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
    cmd(
        "solid.move",
        json!({
            "bodies": [bname],
            "translate": mount_base,
        }),
    )?;

    let grade = params
        .get("material")
        .and_then(|v| v.as_str())
        .unwrap_or("Q345R");
    let rho = catalog::density_kg_m3(grade);
    let mass_kg = elbow_mass_kg(pipe_od, wall_t, bend_r, rho);

    params.insert("standard".into(), json!("GB/T 12459-2025"));
    params.insert("dn".into(), json!(spec.dn_mm));
    params.insert("elbow_radius_kind".into(), json!(radius_kind));
    params.insert("pipe_series".into(), json!(series));
    params.insert("pipe_od_mm".into(), json!(pipe_od));
    params.insert("wall_thickness_mm".into(), json!(wall_t));
    params.insert("bend_radius_mm".into(), json!(bend_r));
    params.insert("mass_kg".into(), json!(mass_kg));
    Ok((
        cname,
        bname,
        format!(
            "GB/T 12459-2025 90°E({radius_kind}) DN{} Φ{pipe_od:.1}×{wall_t:.1} R={bend_r:.0}",
            spec.dn_mm
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::{default_elbow_wall_mm, elbow_mass_kg};

    #[test]
    fn elbow_mass_matches_dn100_lr_physical_weight() {
        // DN100 LR: Φ114.3×6.0, R=152.0, 碳钢 ρ=7850 kg/m³ -> 理论净重约 3.83 kg
        let w = elbow_mass_kg(114.3, default_elbow_wall_mm(100), 152.0, 7850.0);
        assert!((w - 3.83).abs() < 0.05, "unexpected DN100 LR elbow mass: {w}");
    }
}
