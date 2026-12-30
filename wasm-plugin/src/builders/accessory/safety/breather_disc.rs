//! SY/T 0511.1 呼吸阀 / GB 5908 阻火器与 GB/T 567.1 爆破片建造器。

use super::*;

pub(in crate::builders::accessory) fn build_breather_or_arrestor(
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
pub(in crate::builders::accessory) fn build_rupture_disc(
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

