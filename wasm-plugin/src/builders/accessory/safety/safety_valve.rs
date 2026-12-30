//! GB/T 12243-2021 弹簧安全阀建造器。

use super::*;

pub(in crate::builders::accessory) fn build_safety_valve(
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

