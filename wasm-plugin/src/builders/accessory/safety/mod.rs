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


mod breather_disc;
mod elbow;
mod safety_valve;

pub(super) use breather_disc::{build_breather_or_arrestor, build_rupture_disc};
pub(crate) use elbow::default_elbow_wall_mm;
#[cfg(test)]
pub(crate) use elbow::elbow_mass_kg;
pub(super) use elbow::build_elbow;
pub(super) use safety_valve::build_safety_valve;

struct MountNozzleStub {
    valve_base: [f64; 3],
    pair_base: [f64; 3],
    pair_thk: f64,
    stub_offset: f64,
    valve_axis: [f64; 3],
    valve_u: [f64; 3],
    valve_v: [f64; 3],
    is_elbow: bool,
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


pub(super) fn safety_inlet_bore_r(pipe_r: f64, dn: f64, min_r: f64) -> f64 {
    (pipe_r - 4.0).max(dn * 0.42).max(min_r)
}

/// 立式容器筒壁侧壁安装安全阀/呼吸阀/阻火器时，用水平短接管 + 90° 解析圆环弯头将其转为严格竖直向上（+X，旋 -90° 后为 +Z）。
#[allow(clippy::too_many_arguments)]
fn build_vertical_elbow_stub(
    bname: &str,
    mount_base: [f64; 3],
    d: [f64; 3],
    pipe_r: f64,
    bore_r: f64,
    flg_std: &catalog::FlangeDims,
    gsk_r_out: f64,
    gsk_r_in: f64,
) -> Result<MountNozzleStub, PluginError> {
    let flg_r = flg_std.od_mm * 0.5;
    let flg_t = flg_std.thickness_mm.max(14.0);
    let gsk_t = 4.5;
    let reach = (flg_r + 65.0).max(105.0);
    // 取消 140 mm 硬上限：保证 DN250 等大口径呼吸阀内弧半径仍 ≥ 0.5 * pipe_r + 15 mm，杜绝自交畸变
    let bend_r = (pipe_r * 3.0).max(45.0).max(pipe_r * 1.5 + 15.0);
    let valve_axis = [1.0, 0.0, 0.0];
    let valve_u = d; // 排放口背离塔体朝径向外侧
    let valve_v = [
        valve_axis[1] * valve_u[2] - valve_axis[2] * valve_u[1],
        valve_axis[2] * valve_u[0] - valve_axis[0] * valve_u[2],
        valve_axis[0] * valve_u[1] - valve_axis[1] * valve_u[0],
    ];

    // 1) 先实心构建水平加强管座（外径 pipe_r + 3.0，消除与弯头入口 360° 零角相切退化）、90° 圆环弯头与配对法兰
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

    // 2) 90° 解析圆环回转弯头（3 段 120° 弧防劣弧）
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

    // 3) 弯头顶面配对法兰（朝 +X 向上）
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

    // 4) 先实心合并（短节 + 弯头 + 配对法兰），再统一开孔：
    //    两段直孔半径略大 0.3 mm，弯曲内孔按 bore_r 转 94° 覆盖两端，消除同半径圆柱面∩环面的 SMLib 奇异重合边
    cmd(
        "solid.combine",
        json!({
            "target": stub_pipe,
            "tools": [elbow_b, stub_flg],
            "operation": "join",
            "keep_tools": false,
        }),
    )?;
    cmd(
        "solid.cylinder",
        json!({
            "radius": bore_r + 0.3,
            "height": reach + 10.5,
            "base": [
                mount_base[0] - d[0] * 10.0,
                mount_base[1] - d[1] * 10.0,
                mount_base[2] - d[2] * 10.0,
            ],
            "axis": d,
            "operation": "cut",
            "targets": [stub_pipe],
        }),
    )?;
    cmd(
        "solid.cylinder",
        json!({
            "radius": bore_r + 0.3,
            "height": flg_t + 6.0,
            "base": [
                elbow_out[0] - valve_axis[0] * 0.5,
                elbow_out[1] - valve_axis[1] * 0.5,
                elbow_out[2] - valve_axis[2] * 0.5,
            ],
            "axis": valve_axis,
            "operation": "cut",
            "targets": [stub_pipe],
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
            "angle": 94.0,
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
            "angle": -2.0,
        }),
    )?;
    cmd(
        "solid.move",
        json!({
            "bodies": [bore_b],
            "translate": [-bend_r, 0.0, 0.0],
        }),
    )?;
    if let Some((ra, ang)) = rot_axis_angle([-1.0, 0.0, 0.0], d) {
        cmd(
            "solid.move",
            json!({
                "bodies": [bore_b],
                "origin": [0.0, 0.0, 0.0],
                "axis": ra,
                "angle": ang,
            }),
        )?;
    }
    cmd(
        "solid.move",
        json!({
            "bodies": [bore_b],
            "translate": elbow_in,
        }),
    )?;
    cmd(
        "solid.combine",
        json!({
            "target": stub_pipe,
            "tools": [bore_b],
            "operation": "cut",
            "keep_tools": false,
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
        tools: vec![stub_gsk, stub_pipe],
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
        // 按自上而下依次物理接触顺序排列（stub_gsk 接 valve_base → stub_flg → stub_pipe），保证 Combine 全程单连通无警告
        tools: vec![stub_gsk, stub_flg, stub_pipe],
    })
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
