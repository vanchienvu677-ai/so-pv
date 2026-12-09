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
use crate::geometry::{create_component, radial_dir};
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
    ) {
        return Err(invalid(
            "internal_type",
            "内件类型只能是 demister / impingement_plate / vortex_breaker / packing_support / insulation_ring / tray_support_ring（塔板支承圈）/ liquid_distributor（液体分布器）/ liquid_collector（受液盘）",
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
            // HG/T 21618-1998 丝网除沫器：默认厚 100/150 mm + 支撑圈
            let h = input.height_mm.unwrap_or(100.0);
            let d_pad = input.diameter_mm.unwrap_or((di - 10.0).max(200.0));
            control::progress(0.25, &format!("创建丝网除沫器 {id}：Ø{d_pad:.0}×H{h:.0}"));
            let (_cid, cname, bname) = create_component(&format!("DEMISTER_DN{d_pad:.0}"))?;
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
                cmd(
                    "solid.combine",
                    json!({
                        "target": bname,
                        "tools": [ring],
                        "operation": "join",
                        "keep_tools": false,
                    }),
                )?;
            }
            params.insert("standard".into(), json!("HG/T 21618-1998"));
            params.insert("diameter_mm".into(), json!(d_pad));
            params.insert("height_mm".into(), json!(h));
            (cname, bname, format!("丝网除沫器 Ø{d_pad:.0}×{h:.0}"))
        }
        "impingement_plate" => {
            let plate_d = input.diameter_mm.unwrap_or(250.0);
            let thk = input.thickness_mm.unwrap_or(10.0);
            let stand = input.height_mm.unwrap_or(100.0);
            let d = radial_dir(input.angle_deg);
            let r_pos = (di / 2.0 - stand).max(50.0);
            control::progress(0.25, &format!("创建防冲板 {id}：Ø{plate_d:.0}×δ{thk:.0}"));
            let (_cid, cname, bname) = create_component("IMPINGEMENT_PLATE")?;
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
            params.insert("diameter_mm".into(), json!(plate_d));
            params.insert("thickness_mm".into(), json!(thk));
            (cname, bname, format!("防冲板 Ø{plate_d:.0}×δ{thk:.0}"))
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
            let blade_pts = vec![
                [-span / 2.0, 0.0],
                [span / 2.0, 0.0],
                [span / 2.0, h],
                [-span / 2.0, h],
            ];
            let mut first = true;
            for (bi, (x_dir, y_dir)) in [(axial, n_in), (tang, n_in)].iter().enumerate() {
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
                    json!({ "points": blade_pts.clone(), "closed": true }),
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
            params.insert("diameter_mm".into(), json!(span));
            params.insert("height_mm".into(), json!(h));
            params.insert("blade_count".into(), json!(4));
            params.insert("hub_od_mm".into(), json!(hub_od));
            (
                cname,
                bname,
                format!("防涡板 十字四象限 Ø{span:.0}×H{h:.0}"),
            )
        }
        "packing_support" => {
            let h = input.height_mm.unwrap_or(50.0);
            let d_grid = input.diameter_mm.unwrap_or((di - 12.0).max(200.0));
            control::progress(0.25, &format!("创建填料支撑格栅 {id}：Ø{d_grid:.0}"));
            let (_cid, cname, bname) = create_component(&format!("PACKING_GRID_DN{d_grid:.0}"))?;
            cmd(
                "solid.cylinder",
                json!({
                    "radius": d_grid / 2.0,
                    "height": h,
                    "base": [x_abs - h / 2.0, 0.0, 0.0],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "new",
                    "body_name": bname,
                }),
            )?;
            params.insert("diameter_mm".into(), json!(d_grid));
            params.insert("height_mm".into(), json!(h));
            (cname, bname, format!("填料格栅 Ø{d_grid:.0}×{h:.0}"))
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
            params.insert("insulation_thickness_mm".into(), json!(ins_t));
            params.insert("ring_width_mm".into(), json!(ring_w));
            params.insert("thickness_mm".into(), json!(ring_t));
            params.insert("shell_od_mm".into(), json!(di + 2.0 * t_shell));
            (cname, bname, format!("保温圈 {ring_w:.0}×δ{ring_t:.0}"))
        }
        "tray_support_ring" => {
            // JB/T 1205 / HG/T 20585 塔板支承圈：环宽按塔径 50~75 mm，厚度 10~12 mm
            let ring_w = input.height_mm.unwrap_or_else(|| {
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
                .unwrap_or_else(|| if di <= 1600.0 { 10.0 } else { 12.0 });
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
            // 槽盘式液体分布器：环形外筒 + 底板
            let d_dist = input.diameter_mm.unwrap_or((di - 20.0).max(200.0));
            let h = input.height_mm.unwrap_or(200.0);
            let thk = input.thickness_mm.unwrap_or(4.0);
            control::progress(0.25, &format!("创建液体分布器 {id}：Ø{d_dist:.0}×H{h:.0}"));
            let (_cid, cname, bname) = create_component(&format!("LIQ_DIST_DN{d_dist:.0}"))?;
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
            }
            params.insert("standard".into(), json!("HG/T 21513-2014"));
            params.insert("diameter_mm".into(), json!(d_dist));
            params.insert("height_mm".into(), json!(h));
            params.insert("thickness_mm".into(), json!(thk));
            (cname, bname, format!("液体分布器 Ø{d_dist:.0}×H{h:.0}"))
        }
        "liquid_collector" => {
            // 升气管受液盘/液体收集器：底盘 + 居中升气烟囱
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
                    "height": thk,
                    "base": [x_abs - h / 2.0, 0.0, 0.0],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "new",
                    "body_name": bname,
                }),
            )?;
            if !preview {
                let riser = format!("{bname}_riser");
                let r_riser = (d_col * 0.22).clamp(40.0, 260.0);
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": r_riser,
                        "height": h,
                        "base": [x_abs - h / 2.0, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "new",
                        "body_name": riser,
                    }),
                )?;
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": (r_riser - thk).max(20.0),
                        "height": h + 20.0,
                        "base": [x_abs - h / 2.0 - 10.0, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "cut",
                        "targets": [riser],
                    }),
                )?;
                cmd(
                    "solid.combine",
                    json!({
                        "target": bname,
                        "tools": [riser],
                        "operation": "join",
                        "keep_tools": false,
                    }),
                )?;
            }
            params.insert("standard".into(), json!("HG/T 21513-2014"));
            params.insert("diameter_mm".into(), json!(d_col));
            params.insert("height_mm".into(), json!(h));
            params.insert("thickness_mm".into(), json!(thk));
            (cname, bname, format!("受液盘 Ø{d_col:.0}×H{h:.0}"))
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
