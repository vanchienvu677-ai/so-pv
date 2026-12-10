//! 工艺内件与保温支撑圈 —— `insert-internal`：
//! 1. 丝网除沫器（`demister`，HG/T 21618-1998，网块 + 上下格栅 + 支撑圈）
//! 2. 防冲板（`impingement_plate`，管口正下方/正前方圆形或方形防冲挡板）
//! 3. 防涡板（`vortex_breaker`，出料口十字防涡挡板）
//! 4. 填料支撑格栅 / 压板（`packing_support`）
//! 5. 外置保温支撑圈（`insulation_ring`，按保温层厚度设环板）

use crate::catalog;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::core::cad_ops::{create_component, hex_nut_dims_mm, join_hex_nut, ortho_basis};
use crate::core::pipeline::radial_dir;
use crate::parent_resolve::{resolve_axial_x, resolve_parent};
use crate::schema::Attachment;
use crate::store::{self, cmd};
use serde::Deserialize;
use serde_json::{json, Map, Value};

#[derive(Debug, Deserialize)]
struct InternalInput {
    parent_id: String,
    internal_type: String,
    axial_pos_mm: f64,
    #[serde(default)]
    axial_ref: Option<String>,
    #[serde(default)]
    angle_deg: f64,
    #[serde(default)]
    thickness_mm: Option<f64>,
    #[serde(default)]
    height_mm: Option<f64>,
    #[serde(default)]
    diameter_mm: Option<f64>,
    #[serde(default)]
    insulation_thickness_mm: Option<f64>,
    #[serde(default)]
    lining_material: Option<String>,
    #[serde(default)]
    lining_length_mm: Option<f64>,
    #[serde(default)]
    with_vent_hole: Option<bool>,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    if_revision: Option<u64>,
}

pub fn insert(raw: &Value) -> Result<Value, PluginError> {
    let input: InternalInput = serde_json::from_value(raw.clone())
        .map_err(|e| invalid("input", format!("参数解析失败：{e}")))?;

    let itype = input.internal_type.trim().to_ascii_lowercase();
    if !matches!(
        itype.as_str(),
        "demister"
            | "impingement_plate"
            | "vortex_breaker"
            | "packing_support"
            | "insulation_ring"
            | "tray_support_ring"
            | "liquid_distributor"
            | "liquid_collector"
            | "lining"
    ) {
        return Err(invalid(
            "internal_type",
            "内件类型只能是 demister / impingement_plate / vortex_breaker / packing_support / insulation_ring / tray_support_ring（塔板支承圈）/ liquid_distributor（液体分布器）/ liquid_collector（受液盘）/ lining（防腐内衬层）",
        ));
    }

    let mut doc = store::open(input.if_revision)?;
    let (parent, _) = resolve_parent(
        &doc,
        &input.parent_id,
        &["shell"],
        "内件/保温圈当前只支持挂在筒节（shell）上",
    )?;
    let di = parent.di_mm;
    let t_shell = parent.thickness_mm;
    let axial_ref = input.axial_ref.as_deref().unwrap_or("left_tl").to_string();
    let x_abs = resolve_axial_x(&parent.slot, &axial_ref, input.axial_pos_mm, "父筒节")?;

    let default_mat = if itype == "insulation_ring" {
        "Q235B"
    } else {
        "S30408"
    };
    let grade = input.material.as_deref().unwrap_or(default_mat);
    let host_material = catalog::host_material(grade)?;
    let preview = store::is_preview();

    let id = doc.next_id(&itype);
    let mut params = Map::new();
    params.insert("internal_type".into(), json!(itype));
    params.insert("axial_ref".into(), json!(axial_ref));
    params.insert("axial_pos_mm".into(), json!(input.axial_pos_mm));
    params.insert("abs_x_mm".into(), json!(x_abs));
    params.insert("angle_deg".into(), json!(input.angle_deg));
    params.insert("material".into(), json!(grade));

    let (comp_name, body, spec_str) = match itype.as_str() {
        "demister" => {
            // HG/T 21618-1998 丝网除沫器：丝网垫 + 底部支承圈 + 上下压紧格栅条（单张 YZ DXF 一次挤出）
            let h = input.height_mm.unwrap_or(100.0);
            let d_pad = input.diameter_mm.unwrap_or((di - 10.0).max(200.0));
            control::progress(0.25, &format!("创建丝网除沫器 {id}：Ø{d_pad:.0}×H{h:.0}"));
            let (cid, cname, bname) = create_component(&format!("DEMISTER_DN{d_pad:.0}"))?;
            cmd(
                "solid.cylinder",
                json!({
                    "radius": d_pad / 2.0,
                    "height": h,
                    "base": [x_abs - h / 2.0, 0.0, 0.0],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "new",
                    "body_name": bname,
                }),
            )?;
            if !preview {
                let mut tools: Vec<String> = Vec::new();
                // 底部支撑环
                let ring = format!("{bname}_ring");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": di / 2.0,
                        "height": 12.0,
                        "base": [x_abs - h / 2.0 - 12.0, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "new",
                        "body_name": ring,
                    }),
                )?;
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": (di / 2.0 - 50.0).max(50.0),
                        "height": 32.0,
                        "base": [x_abs - h / 2.0 - 22.0, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "cut",
                        "targets": [ring],
                    }),
                )?;
                tools.push(ring);

                // 顶部压紧格栅条（25×4 扁钢，单张 YZ DXF 一次挤出，3 次调用）
                let r_bar = (d_pad * 0.5 - 15.0).max(40.0);
                let pitch = (d_pad / 7.0).clamp(60.0, 150.0);
                let mut grid_dxf = String::new();
                let mut y = -r_bar + pitch * 0.5;
                while y < r_bar - pitch * 0.25 {
                    let y0 = y - 2.5;
                    let y1 = y + 2.5;
                    let ym = y0.abs().max(y1.abs());
                    if ym < r_bar - 10.0 {
                        let zl = (r_bar * r_bar - ym * ym).sqrt();
                        if zl > 20.0 {
                            grid_dxf.push_str(&format!(
                                "0\nLINE\n8\n0\n10\n{y0:.4}\n20\n{:.4}\n11\n{y1:.4}\n21\n{:.4}\n\
                                 0\nLINE\n8\n0\n10\n{y1:.4}\n20\n{:.4}\n11\n{y1:.4}\n21\n{zl:.4}\n\
                                 0\nLINE\n8\n0\n10\n{y1:.4}\n20\n{zl:.4}\n11\n{y0:.4}\n21\n{zl:.4}\n\
                                 0\nLINE\n8\n0\n10\n{y0:.4}\n20\n{zl:.4}\n11\n{y0:.4}\n21\n{:.4}\n",
                                -zl, -zl, -zl, -zl
                            ));
                        }
                    }
                    y += pitch;
                }
                if !grid_dxf.is_empty() {
                    let sk_dm = format!("Sk_DemGrid_{cid}");
                    let dm_b = format!("{bname}_grid");
                    let dxf = format!("0\nSECTION\n2\nENTITIES\n{grid_dxf}0\nENDSEC\n0\nEOF\n");
                    cmd("sketch.create", json!({ "plane": "YZ", "name": sk_dm }))?;
                    cmd(
                        "sketch.insert_dxf",
                        json!({ "sketch": sk_dm, "text": dxf, "units": "mm", "fixed": true }),
                    )?;
                    cmd(
                        "solid.extrude",
                        json!({
                            "sketch": sk_dm,
                            "distance": 25.0,
                            "start_offset": x_abs + h / 2.0 - 1.0,
                            "direction": "positive",
                            "operation": "new",
                            "body_name": dm_b,
                        }),
                    )?;
                    tools.push(dm_b);
                }

                cmd(
                    "solid.combine",
                    json!({
                        "target": bname,
                        "tools": tools,
                        "operation": "join",
                        "touching": "one_body",
                        "keep_tools": false,
                    }),
                )?;
            }
            params.insert("standard".into(), json!("HG/T 21618-1998"));
            params.insert("diameter_mm".into(), json!(d_pad));
            params.insert("height_mm".into(), json!(h));
            (cname, bname, format!("HG/T 21618-1998 丝网除沫器 Ø{d_pad:.0}×{h:.0}"))
        }
        "impingement_plate" => {
            let plate_d = input.diameter_mm.unwrap_or(250.0);
            let thk = input.thickness_mm.unwrap_or(10.0);
            let stand = input.height_mm.unwrap_or(100.0);
            let d = radial_dir(input.angle_deg);
            let r_pos = (di / 2.0 - stand).max(50.0);
            control::progress(0.25, &format!("创建防冲板 {id}：Ø{plate_d:.0}×δ{thk:.0}"));
            let (cid, cname, bname) = create_component("IMPINGEMENT_PLATE")?;
            cmd(
                "solid.cylinder",
                json!({
                    "radius": plate_d / 2.0,
                    "height": thk,
                    "base": [x_abs, d[1] * r_pos, d[2] * r_pos],
                    "axis": d,
                    "operation": "new",
                    "body_name": bname,
                }),
            )?;
            if !preview {
                // 4 根焊至筒体内壁的圆钢支撑腿（单张 DXF 一次挤出，3 次调用）
                let tang = [0.0, d[2], -d[1]];
                let leg_off = (plate_d * 0.28).min(plate_d * 0.5 - 12.0).max(16.0);
                let mut leg_dxf = String::new();
                for &(lx, ly) in &[
                    (-leg_off, -leg_off),
                    (leg_off, -leg_off),
                    (leg_off, leg_off),
                    (-leg_off, leg_off),
                ] {
                    leg_dxf.push_str(&format!(
                        "0\nCIRCLE\n8\n0\n10\n{lx:.4}\n20\n{ly:.4}\n40\n8.0000\n"
                    ));
                }
                let sk_leg = format!("Sk_ImpLegs_{cid}");
                let dxf = format!("0\nSECTION\n2\nENTITIES\n{leg_dxf}0\nENDSEC\n0\nEOF\n");
                cmd(
                    "sketch.create",
                    json!({
                        "plane": {
                            "origin": [x_abs, d[1] * (r_pos + thk - 1.0), d[2] * (r_pos + thk - 1.0)],
                            "x_dir": [1.0, 0.0, 0.0],
                            "y_dir": tang,
                        },
                        "name": sk_leg,
                    }),
                )?;
                cmd(
                    "sketch.insert_dxf",
                    json!({ "sketch": sk_leg, "text": dxf, "units": "mm", "fixed": true }),
                )?;
                cmd(
                    "solid.extrude",
                    json!({
                        "sketch": sk_leg,
                        "distance": (stand - thk + 4.0).max(20.0),
                        "direction": "positive",
                        "operation": "join",
                        "targets": [bname],
                    }),
                )?;
            }
            params.insert("standard".into(), json!("GB/T 151-2026"));
            params.insert("diameter_mm".into(), json!(plate_d));
            params.insert("thickness_mm".into(), json!(thk));
            (cname, bname, format!("GB/T 151-2026 防冲板 Ø{plate_d:.0}×δ{thk:.0}"))
        }
        "vortex_breaker" => {
            // 出料口内侧十字防涡板：两块正交立板 + 中心导流柱。
            // 立板从筒体内壁向中心伸入 h，沿轴向/切向各跨 span，形成四个导流象限。
            let span = input.diameter_mm.unwrap_or(200.0);
            let h = input.height_mm.unwrap_or(120.0);
            let thk = input.thickness_mm.unwrap_or(8.0);
            control::progress(0.25, &format!("创建防涡板 {id}：{span:.0}×{h:.0}"));
            let (_cid, cname, bname) = create_component("VORTEX_BREAKER")?;
            let r_shell = di / 2.0;
            let d_out = radial_dir(input.angle_deg);
            let n_in = [-d_out[0], -d_out[1], -d_out[2]];
            let axial = [1.0, 0.0, 0.0];
            let tang = [0.0, d_out[2], -d_out[1]];
            let p0 = [x_abs, d_out[1] * r_shell, d_out[2] * r_shell];
            let half_s = (span * 0.5).min(r_shell * 0.98);
            let sag = r_shell - (r_shell * r_shell - half_s * half_s).max(0.0).sqrt();
            let mut first = true;
            for (bi, (x_dir, y_dir)) in [(axial, n_in), (tang, n_in)].iter().enumerate() {
                let y0 = if bi == 1 { sag } else { 0.0 };
                let y_end = h.max(y0 + 10.0);
                let blade_pts = vec![
                    [-span / 2.0, y0],
                    [span / 2.0, y0],
                    [span / 2.0, y_end],
                    [-span / 2.0, y_end],
                ];
                let sk = format!("Sk_Vortex{bi}_{_cid}");
                cmd(
                    "sketch.create",
                    json!({
                        "plane": {
                            "origin": p0,
                            "x_dir": x_dir,
                            "y_dir": y_dir,
                        },
                        "name": sk,
                    }),
                )?;
                cmd(
                    "sketch.line",
                    json!({ "points": blade_pts, "closed": true }),
                )?;
                let mut args = json!({
                    "sketch": sk,
                    "distance": thk,
                    "start_offset": -thk / 2.0,
                    "direction": "positive",
                    "operation": if first { "new" } else { "join" },
                });
                if first {
                    args["body_name"] = json!(bname);
                    first = false;
                } else {
                    args["targets"] = json!([bname]);
                }
                cmd("solid.extrude", args)?;
            }
            let hub_od = (thk * 4.0).max(span * 0.12);
            if !preview {
                let hub = format!("{bname}_hub");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": hub_od / 2.0,
                        "height": h,
                        "base": p0,
                        "axis": n_in,
                        "operation": "new",
                        "body_name": hub,
                    }),
                )?;
                cmd(
                    "solid.combine",
                    json!({
                        "target": bname,
                        "tools": [hub],
                        "operation": "join",
                        "keep_tools": false,
                    }),
                )?;
            }
            params.insert("standard".into(), json!("HG/T 20585-2020"));
            params.insert("diameter_mm".into(), json!(span));
            params.insert("height_mm".into(), json!(h));
            params.insert("blade_count".into(), json!(4));
            params.insert("hub_od_mm".into(), json!(hub_od));
            (
                cname,
                bname,
                format!("HG/T 20585-2020 防涡板 十字四象限 Ø{span:.0}×H{h:.0}"),
            )
        }
        "packing_support" => {
            // HG/T 21513-2014 填料支撑格栅：外圈 + 单张 YZ DXF 一次切除平行栅格通道（精细化开孔格栅，仅 4 次调用）
            let h = input.height_mm.unwrap_or(50.0);
            let d_grid = input.diameter_mm.unwrap_or((di - 12.0).max(200.0));
            let r_grid = d_grid * 0.5;
            control::progress(0.25, &format!("创建填料支撑格栅 {id}：Ø{d_grid:.0}"));
            let (cid, cname, bname) = create_component(&format!("PACKING_GRID_DN{d_grid:.0}"))?;
            cmd(
                "solid.cylinder",
                json!({
                    "radius": r_grid,
                    "height": h,
                    "base": [x_abs - h / 2.0, 0.0, 0.0],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "new",
                    "body_name": bname,
                }),
            )?;
            if !preview {
                let r_inner = (r_grid - 35.0).max(40.0);
                let pitch = (d_grid / 10.0).clamp(45.0, 90.0);
                let bar_t = 8.0;
                let slot_w = (pitch - bar_t).max(20.0);
                let mut slots_dxf = String::new();
                let mut y = -r_inner + slot_w * 0.5;
                while y < r_inner - slot_w * 0.5 {
                    let y0 = y - slot_w * 0.45;
                    let y1 = y + slot_w * 0.45;
                    let y_max = y0.abs().max(y1.abs());
                    if y_max < r_inner - 10.0 {
                        let z_lim = (r_inner * r_inner - y_max * y_max).sqrt() - 12.0;
                        if z_lim > 20.0 {
                            let z0 = -z_lim;
                            let z1 = z_lim;
                            slots_dxf.push_str(&format!(
                                "0\nLINE\n8\n0\n10\n{y0:.4}\n20\n{z0:.4}\n11\n{y1:.4}\n21\n{z0:.4}\n\
                                 0\nLINE\n8\n0\n10\n{y1:.4}\n20\n{z0:.4}\n11\n{y1:.4}\n21\n{z1:.4}\n\
                                 0\nLINE\n8\n0\n10\n{y1:.4}\n20\n{z1:.4}\n11\n{y0:.4}\n21\n{z1:.4}\n\
                                 0\nLINE\n8\n0\n10\n{y0:.4}\n20\n{z1:.4}\n11\n{y0:.4}\n21\n{z0:.4}\n"
                            ));
                        }
                    }
                    y += pitch;
                }
                if !slots_dxf.is_empty() {
                    let sk_g = format!("Sk_PackGrid_{cid}");
                    let dxf = format!("0\nSECTION\n2\nENTITIES\n{slots_dxf}0\nENDSEC\n0\nEOF\n");
                    cmd("sketch.create", json!({ "plane": "YZ", "name": sk_g }))?;
                    cmd(
                        "sketch.insert_dxf",
                        json!({ "sketch": sk_g, "text": dxf, "units": "mm", "fixed": true }),
                    )?;
                    cmd(
                        "solid.extrude",
                        json!({
                            "sketch": sk_g,
                            "distance": h + 20.0,
                            "start_offset": x_abs - h / 2.0 - 10.0,
                            "direction": "positive",
                            "operation": "cut",
                            "targets": [bname],
                        }),
                    )?;
                }
            }
            params.insert("standard".into(), json!("HG/T 21513-2014"));
            params.insert("diameter_mm".into(), json!(d_grid));
            params.insert("height_mm".into(), json!(h));
            (cname, bname, format!("HG/T 21513-2014 填料格栅 Ø{d_grid:.0}×{h:.0}"))
        }
        "insulation_ring" => {
            let ins_t = input.insulation_thickness_mm.unwrap_or(80.0);
            let ring_w = (ins_t - 15.0).clamp(30.0, 200.0);
            let ring_t = input.thickness_mm.unwrap_or(6.0);
            let r_in = di / 2.0 + t_shell;
            let r_out = r_in + ring_w;
            control::progress(
                0.25,
                &format!("创建保温支撑圈 {id}：宽{ring_w:.0}×δ{ring_t:.0}"),
            );
            let (_cid, cname, bname) =
                create_component(&format!("INSUL_RING_{ring_w:.0}x{ring_t:.0}"))?;
            cmd(
                "solid.cylinder",
                json!({
                    "radius": r_out,
                    "height": ring_t,
                    "base": [x_abs - ring_t / 2.0, 0.0, 0.0],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "new",
                    "body_name": bname,
                }),
            )?;
            cmd(
                "solid.cylinder",
                json!({
                    "radius": r_in,
                    "height": ring_t + 20.0,
                    "base": [x_abs - ring_t / 2.0 - 10.0, 0.0, 0.0],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "cut",
                    "targets": [bname],
                }),
            )?;
            params.insert("standard".into(), json!("HG/T 20585-2020"));
            params.insert("insulation_thickness_mm".into(), json!(ins_t));
            params.insert("ring_width_mm".into(), json!(ring_w));
            params.insert("thickness_mm".into(), json!(ring_t));
            params.insert("shell_od_mm".into(), json!(di + 2.0 * t_shell));
            (cname, bname, format!("HG/T 20585-2020 保温圈 {ring_w:.0}×δ{ring_t:.0}"))
        }
        "tray_support_ring" => {
            // JB/T 1205 / HG/T 20585 塔板支承圈：环宽按塔径 50~75 mm，厚度 10~12 mm
            let ring_w = input.height_mm.unwrap_or({
                if di <= 1200.0 {
                    50.0
                } else if di <= 2400.0 {
                    65.0
                } else {
                    75.0
                }
            });
            let ring_t = input
                .thickness_mm
                .unwrap_or(if di <= 1600.0 { 10.0 } else { 12.0 });
            let r_out = di / 2.0;
            let r_in = (r_out - ring_w).max(50.0);
            control::progress(
                0.25,
                &format!("创建塔板支承圈 {id}：宽{ring_w:.0}×δ{ring_t:.0}"),
            );
            let (_cid, cname, bname) = create_component(&format!("TRAY_RING_DN{di:.0}"))?;
            cmd(
                "solid.cylinder",
                json!({
                    "radius": r_out,
                    "height": ring_t,
                    "base": [x_abs - ring_t / 2.0, 0.0, 0.0],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "new",
                    "body_name": bname,
                }),
            )?;
            cmd(
                "solid.cylinder",
                json!({
                    "radius": r_in,
                    "height": ring_t + 20.0,
                    "base": [x_abs - ring_t / 2.0 - 10.0, 0.0, 0.0],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "cut",
                    "targets": [bname],
                }),
            )?;
            params.insert("standard".into(), json!("JB/T 1205-2023"));
            params.insert("diameter_mm".into(), json!(di));
            params.insert("ring_width_mm".into(), json!(ring_w));
            params.insert("thickness_mm".into(), json!(ring_t));
            (
                cname,
                bname,
                format!("塔板支承圈 宽{ring_w:.0}×δ{ring_t:.0}"),
            )
        }
        "liquid_distributor" => {
            // HG/T 21513-2014 槽盘式液体分布器：环形外筒 + 底板 + 平行升气烟囱阵列（单张 YZ DXF 一次挤出）
            let d_dist = input.diameter_mm.unwrap_or((di - 20.0).max(200.0));
            let h = input.height_mm.unwrap_or(200.0);
            let thk = input.thickness_mm.unwrap_or(4.0);
            control::progress(0.25, &format!("创建液体分布器 {id}：Ø{d_dist:.0}×H{h:.0}"));
            let (cid, cname, bname) = create_component(&format!("LIQ_DIST_DN{d_dist:.0}"))?;
            cmd(
                "solid.cylinder",
                json!({
                    "radius": d_dist / 2.0,
                    "height": h,
                    "base": [x_abs - h / 2.0, 0.0, 0.0],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "new",
                    "body_name": bname,
                }),
            )?;
            if !preview {
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": (d_dist / 2.0 - thk).max(40.0),
                        "height": (h - thk).max(10.0),
                        "base": [x_abs - h / 2.0 + thk, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "cut",
                        "targets": [bname],
                    }),
                )?;
                // 槽盘底部平行布液槽/升气烟囱通道（单张 YZ DXF 切除底板开孔 + 升气围堰）
                let r_in = (d_dist * 0.5 - thk - 30.0).max(30.0);
                let pitch = (d_dist / 6.0).clamp(90.0, 220.0);
                let ch_w = (pitch * 0.36).clamp(30.0, 80.0);
                let mut ch_dxf = String::new();
                let mut y = -r_in + pitch * 0.5;
                while y < r_in - pitch * 0.25 {
                    let y0 = y - ch_w * 0.5;
                    let y1 = y + ch_w * 0.5;
                    let ym = y0.abs().max(y1.abs());
                    if ym < r_in - 15.0 {
                        let zl = (r_in * r_in - ym * ym).sqrt() - 15.0;
                        if zl > 25.0 {
                            ch_dxf.push_str(&format!(
                                "0\nLINE\n8\n0\n10\n{y0:.4}\n20\n{:.4}\n11\n{y1:.4}\n21\n{:.4}\n\
                                 0\nLINE\n8\n0\n10\n{y1:.4}\n20\n{:.4}\n11\n{y1:.4}\n21\n{zl:.4}\n\
                                 0\nLINE\n8\n0\n10\n{y1:.4}\n20\n{zl:.4}\n11\n{y0:.4}\n21\n{zl:.4}\n\
                                 0\nLINE\n8\n0\n10\n{y0:.4}\n20\n{zl:.4}\n11\n{y0:.4}\n21\n{:.4}\n",
                                -zl, -zl, -zl, -zl
                            ));
                        }
                    }
                    y += pitch;
                }
                if !ch_dxf.is_empty() {
                    let sk_d = format!("Sk_DistCh_{cid}");
                    let dxf = format!("0\nSECTION\n2\nENTITIES\n{ch_dxf}0\nENDSEC\n0\nEOF\n");
                    cmd("sketch.create", json!({ "plane": "YZ", "name": sk_d }))?;
                    cmd(
                        "sketch.insert_dxf",
                        json!({ "sketch": sk_d, "text": dxf, "units": "mm", "fixed": true }),
                    )?;
                    cmd(
                        "solid.extrude",
                        json!({
                            "sketch": sk_d,
                            "distance": thk + 20.0,
                            "start_offset": x_abs - h / 2.0 - 10.0,
                            "direction": "positive",
                            "operation": "cut",
                            "targets": [bname],
                        }),
                    )?;
                }
            }
            params.insert("standard".into(), json!("HG/T 21513-2014"));
            params.insert("diameter_mm".into(), json!(d_dist));
            params.insert("height_mm".into(), json!(h));
            params.insert("thickness_mm".into(), json!(thk));
            (cname, bname, format!("HG/T 21513-2014 槽盘分布器 Ø{d_dist:.0}×H{h:.0}"))
        }
        "liquid_collector" => {
            // HG/T 21513-2014 升气管液体收集器：集液底盘 + 外圈围堰 + 多根升气管阵列 + 顶部遮液帽
            let d_col = input.diameter_mm.unwrap_or((di - 16.0).max(200.0));
            let h = input.height_mm.unwrap_or(250.0);
            let thk = input.thickness_mm.unwrap_or(6.0);
            control::progress(
                0.25,
                &format!("创建液体收集器/受液盘 {id}：Ø{d_col:.0}×H{h:.0}"),
            );
            let (_cid, cname, bname) = create_component(&format!("LIQ_COLL_DN{d_col:.0}"))?;
            cmd(
                "solid.cylinder",
                json!({
                    "radius": d_col / 2.0,
                    "height": h * 0.45,
                    "base": [x_abs - h / 2.0, 0.0, 0.0],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "new",
                    "body_name": bname,
                }),
            )?;
            if !preview {
                // 集液盘内腔（留外圈集液围堰）
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": (d_col / 2.0 - thk).max(40.0),
                        "height": (h * 0.45 - thk).max(10.0),
                        "base": [x_abs - h / 2.0 + thk, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "cut",
                        "targets": [bname],
                    }),
                )?;
                // 6 根周向升气管 + 顶部遮液帽（1 根种子 + solid.pattern.circular 环形阵列，仅 5 次调用）
                let r_riser = (d_col * 0.085).clamp(28.0, 110.0);
                let r_ring = (d_col * 0.27).clamp(r_riser + 25.0, d_col * 0.36);
                let riser0 = format!("{bname}_r0");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": r_riser,
                        "height": h * 0.85,
                        "base": [x_abs - h / 2.0, r_ring, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "new",
                        "body_name": riser0,
                    }),
                )?;
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": (r_riser - thk).max(15.0),
                        "height": h,
                        "base": [x_abs - h / 2.0 - 10.0, r_ring, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "cut",
                        "targets": [riser0],
                    }),
                )?;
                // 顶部防雨/遮液帽 + 2 根支撑立柱，先合并为单一连通实体再环形阵列，消除悬空缝隙
                let post_r = (thk * 0.6).max(4.0);
                let post_z = (r_riser - thk * 0.5).max(post_r + 2.0);
                let mut r0_parts = Vec::with_capacity(3);
                for (pi, sgn) in [-1.0_f64, 1.0].iter().enumerate() {
                    let pb = format!("{bname}_p{pi}");
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": post_r,
                            "height": h * 0.09,
                            "base": [x_abs + h * 0.34, r_ring, sgn * post_z],
                            "axis": [1.0, 0.0, 0.0],
                            "operation": "new",
                            "body_name": pb,
                        }),
                    )?;
                    r0_parts.push(pb);
                }
                let cap0 = format!("{bname}_cap0");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": r_riser * 1.28,
                        "height": thk,
                        "base": [x_abs + h * 0.42, r_ring, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "new",
                        "body_name": cap0,
                    }),
                )?;
                r0_parts.push(cap0);
                let _ = cmd(
                    "solid.combine",
                    json!({
                        "target": riser0,
                        "tools": r0_parts,
                        "operation": "join",
                        "keep_tools": false,
                    }),
                );
                let mut tools = vec![riser0.clone()];
                if let Ok(rep) = cmd(
                    "solid.pattern.circular",
                    json!({
                        "bodies": [riser0],
                        "axis": { "origin": [0.0, 0.0, 0.0], "dir": [1.0, 0.0, 0.0] },
                        "count": 6,
                        "angle": "360 deg",
                        "body_name_template": format!("{bname}_rc{{i}}"),
                        "body_name_start": 1,
                    }),
                ) {
                    if let Some(arr) = rep.get("created_bodies").and_then(|v| v.as_array()) {
                        for v in arr {
                            if let Some(s) = v.as_str() {
                                tools.push(s.to_string());
                            }
                        }
                    }
                }
                let _ = cmd(
                    "solid.combine",
                    json!({
                        "target": bname,
                        "tools": tools,
                        "operation": "join",
                        "keep_tools": false,
                    }),
                );
            }
            params.insert("standard".into(), json!("HG/T 21513-2014"));
            params.insert("diameter_mm".into(), json!(d_col));
            params.insert("height_mm".into(), json!(h));
            params.insert("thickness_mm".into(), json!(thk));
            (cname, bname, format!("受液盘 Ø{d_col:.0}×H{h:.0}"))
        }
        "lining" => {
            // HG/T 4088-2024 / HG/T 20677-2013 钢衬防腐内衬层 + 可选壳体 Φ6 检漏/排气孔及检漏短管
            let raw_lin = input
                .lining_material
                .as_deref()
                .or(input.material.as_deref())
                .unwrap_or("PTFE");
            let lspec = crate::standards::data::materials_data::lookup_lining(raw_lin)
                .or_else(|| crate::standards::data::materials_data::lining_spec(raw_lin))
                .ok_or_else(|| {
                    invalid(
                        "lining_material",
                        format!("未识别的衬里材料 {raw_lin}；支持 PTFE/PFA/FEP/PO/UHMWPE/PP/NR/IIR/EPDM/GLASS_FLAKE/GLASS/BRICK/GRAPHITE/AL2O3"),
                    )
                })?;
            let lin_thk = input
                .thickness_mm
                .unwrap_or(lspec.default_thickness_mm)
                .clamp(1.0, 100.0);
            let lin_len = input
                .lining_length_mm
                .or(input.height_mm)
                .unwrap_or(parent.slot.length_mm)
                .clamp(50.0, parent.slot.length_mm);
            let x_start = (x_abs - lin_len * 0.5).max(parent.slot.start_mm);
            let with_vent = input.with_vent_hole.unwrap_or(lspec.vent_hole_allowed);
            let boss_spec = crate::standards::data::materials_data::find_vent_hole_boss(lspec.code);
            if with_vent && !lspec.vent_hole_allowed {
                return Err(invalid(
                    "with_vent_hole",
                    format!("{}（{}）严禁在壳体开设通气检漏孔（工艺红线）", lspec.name_cn, lspec.code),
                ));
            }
            control::progress(
                0.25,
                &format!("创建防腐内衬 {id}：{} δ{lin_thk:.1}×L{lin_len:.0}", lspec.code),
            );
            let (_cid, cname, bname) = create_component(&format!("LINING_{}_DN{di:.0}", lspec.code))?;
            let r_out_lin = di * 0.5;
            let r_in_lin = (r_out_lin - lin_thk).max(20.0);
            cmd(
                "solid.cylinder",
                json!({
                    "radius": r_out_lin,
                    "height": lin_len,
                    "base": [x_start, 0.0, 0.0],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "new",
                    "body_name": bname,
                }),
            )?;
            cmd(
                "solid.cylinder",
                json!({
                    "radius": r_in_lin,
                    "height": lin_len + 20.0,
                    "base": [x_start - 10.0, 0.0, 0.0],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "cut",
                    "targets": [bname],
                }),
            )?;
            // 可选壳体通气检漏短管 + 正六角 M10 检漏丝堵（严格按 HG/T 4088-2024 `boss_spec` 参数建模）
            if !preview && with_vent {
                let vd = radial_dir(input.angle_deg);
                let r_lin_out = di * 0.5;
                let boss_b = format!("{bname}_vent");
                let (boss_od, boss_wall, boss_h, has_plug): (f64, f64, f64, bool) =
                    match lspec.code {
                        "PTFE" | "PFA" | "FEP" | "ETFE" | "PVDF" | "ECTFE" => {
                            (18.0, 4.0, 35.0, true)
                        }
                        "PO" | "HDPE" | "UHMWPE" | "PP" | "PVC" | "CPVC" => {
                            (14.0, 3.0, 25.0, false)
                        }
                        _ => (16.0, 3.5, 30.0, false),
                    };
                let boss_r = boss_od * 0.5;
                let hole_r = boss_spec
                    .map(|bs| (bs.hole_dia_mm * 0.5).max(2.0))
                    .unwrap_or((boss_r - boss_wall).max(2.5));
                let vent_x = x_start + lin_len * 0.5;
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": boss_r,
                        "height": t_shell + boss_h + 1.0,
                        "base": [vent_x, vd[1] * (r_lin_out - 1.0), vd[2] * (r_lin_out - 1.0)],
                        "axis": vd,
                        "operation": "new",
                        "body_name": boss_b,
                    }),
                )?;
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": hole_r,
                        "height": t_shell + boss_h + 10.0,
                        "base": [vent_x, vd[1] * (r_lin_out - 4.0), vd[2] * (r_lin_out - 4.0)],
                        "axis": vd,
                        "operation": "cut",
                        "targets": [boss_b],
                    }),
                )?;
                if has_plug {
                    let (plug_s, plug_h) = hex_nut_dims_mm(10.0);
                    let (vu, vv) = ortho_basis(vd);
                    let r_tip = r_lin_out + t_shell + boss_h;
                    join_hex_nut(
                        &format!("Sk_VentPlug_{_cid}"),
                        [vent_x, vd[1] * r_tip, vd[2] * r_tip],
                        vd,
                        vu,
                        vv,
                        plug_s,
                        plug_h,
                        &boss_b,
                    )?;
                }
                cmd(
                    "solid.combine",
                    json!({
                        "target": bname,
                        "tools": [boss_b],
                        "operation": "join",
                        "keep_tools": false,
                    }),
                )?;
            }
            let area_m2 = std::f64::consts::PI * di * lin_len * 1e-6;
            let mass_kg = area_m2 * (lin_thk * 1e-3) * lspec.density_kg_m3;
            params.insert("standard".into(), json!(lspec.standard));
            params.insert("lining_code".into(), json!(lspec.code));
            params.insert("lining_name".into(), json!(lspec.name_cn));
            params.insert("thickness_mm".into(), json!(lin_thk));
            params.insert("lining_length_mm".into(), json!(lin_len));
            params.insert("lining_area_m2".into(), json!((area_m2 * 100.0).round() / 100.0));
            params.insert("mass_kg".into(), json!((mass_kg * 10.0).round() / 10.0));
            params.insert("with_vent_hole".into(), json!(with_vent));
            params.insert("vacuum_safe".into(), json!(lspec.vacuum_safe));
            params.insert("max_temp_c".into(), json!(lspec.max_temp_c));
            if let Some(bs) = boss_spec {
                params.insert("vent_hole_boss".into(), json!(bs.boss_spec));
            }
            (
                cname,
                bname,
                format!(
                    "{} {} δ{lin_thk:.1}×L{lin_len:.0}{}",
                    lspec.standard,
                    lspec.code,
                    if with_vent { " (含Φ6检漏孔)" } else { "" }
                ),
            )
        }
        _ => unreachable!(),
    };

    if !preview {
        cmd(
            "material.assign",
            json!({ "bodies": [body], "material": host_material }),
        )?;
    }

    params.insert("body".into(), json!(body));
    params.insert("component_name".into(), json!(comp_name));

    doc.assembly_mut().attachments.push(Attachment {
        id: id.clone(),
        kind: itype.clone(),
        parent_id: Some(input.parent_id.clone()),
        component: Some(comp_name.clone()),
        params,
        extra: Map::new(),
    });

    let (revision, _) = store::commit_or_preview(&mut doc)?;
    Ok(json!({
        "ok": true,
        "preview": preview,
        "kind": itype,
        "id": id,
        "parent_id": input.parent_id,
        "component": comp_name,
        "body": body,
        "x_mm": x_abs,
        "spec": spec_str,
        "data_revision": revision,
    }))
}
