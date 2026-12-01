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
use crate::schema::Attachment;
use crate::store::{self, cmd};
use crate::topology;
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
        "demister" | "impingement_plate" | "vortex_breaker" | "packing_support" | "insulation_ring"
    ) {
        return Err(invalid(
            "internal_type",
            "内件类型只能是 demister（丝网除沫器）/ impingement_plate（防冲板）/ vortex_breaker（防涡板）/ packing_support（填料支撑格栅）/ insulation_ring（保温支撑圈）",
        ));
    }

    let mut doc = store::open(input.if_revision)?;
    let (slot, di, t_shell) = {
        let assembly = doc.assembly().cloned().unwrap_or_default();
        let slots =
            topology::layout(&assembly.main_components).map_err(|e| invalid("assembly", e))?;
        let comp = assembly
            .main_components
            .iter()
            .find(|c| c.id == input.parent_id)
            .ok_or_else(|| invalid("parent_id", format!("找不到父主构件 {}", input.parent_id)))?;
        if comp.kind != "shell" {
            return Err(invalid("parent_id", "内件/保温圈当前只支持挂在筒节（shell）上"));
        }
        let slot = slots
            .iter()
            .find(|s| s.id == comp.id)
            .cloned()
            .ok_or_else(|| invalid("parent_id", "父件缺少串联槽位"))?;
        let d = comp
            .params
            .get("diameter_mm")
            .and_then(|v| v.as_f64())
            .ok_or_else(|| invalid("parent_id", "父件缺少直径参数"))?;
        let t = comp
            .params
            .get("nominal_thickness_mm")
            .and_then(|v| v.as_f64())
            .ok_or_else(|| invalid("parent_id", "父件缺少壁厚参数"))?;
        let basis = comp
            .params
            .get("diameter_basis")
            .and_then(|v| v.as_str())
            .unwrap_or("ID");
        let di = if basis.eq_ignore_ascii_case("OD") {
            d - 2.0 * t
        } else {
            d
        };
        (slot, di, t)
    };

    let axial_ref = input.axial_ref.as_deref().unwrap_or("left_tl").to_string();
    if input.axial_pos_mm < 0.0 || input.axial_pos_mm > slot.length_mm {
        return Err(invalid(
            "axial_pos_mm",
            format!("轴向位置需在父筒节 0 ~ {:.1} mm 范围内", slot.length_mm),
        ));
    }
    let x_abs = if axial_ref == "right_tl" {
        slot.end_mm() - input.axial_pos_mm
    } else {
        slot.start_mm + input.axial_pos_mm
    };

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
            // 十字防涡板：两块正交板置于出料口内侧
            let span = input.diameter_mm.unwrap_or(200.0);
            let h = input.height_mm.unwrap_or(120.0);
            let thk = input.thickness_mm.unwrap_or(8.0);
            let d = radial_dir(input.angle_deg);
            let r_in = di / 2.0;
            control::progress(0.25, &format!("创建防涡板 {id}：{span:.0}×{h:.0}"));
            let (cid, cname, bname) = create_component("VORTEX_BREAKER")?;
            // 简化：在 YZ 平面沿径向建十字主肋板
            let t_vec = [0.0, d[2], -d[1]];
            let pt = |r: f64, s: f64| [d[1] * r + t_vec[1] * s, d[2] * r + t_vec[2] * s];
            let pts1 = vec![
                pt(r_in - h, -thk / 2.0),
                pt(r_in, -thk / 2.0),
                pt(r_in, thk / 2.0),
                pt(r_in - h, thk / 2.0),
            ];
            let sk1 = format!("Sk_Vortex1_{cid}");
            cmd("sketch.create", json!({ "plane": "YZ", "name": sk1 }))?;
            cmd("sketch.line", json!({ "points": pts1, "closed": true }))?;
            cmd(
                "solid.extrude",
                json!({
                    "sketch": sk1,
                    "distance": span,
                    "start_offset": x_abs - span / 2.0,
                    "direction": "positive",
                    "operation": "new",
                    "body_name": bname,
                }),
            )?;
            if !preview {
                let pts2 = vec![
                    pt(r_in - h, -span / 2.0),
                    pt(r_in, -span / 2.0),
                    pt(r_in, span / 2.0),
                    pt(r_in - h, span / 2.0),
                ];
                let sk2 = format!("Sk_Vortex2_{cid}");
                cmd("sketch.create", json!({ "plane": "YZ", "name": sk2 }))?;
                cmd("sketch.line", json!({ "points": pts2, "closed": true }))?;
                cmd(
                    "solid.extrude",
                    json!({
                        "sketch": sk2,
                        "distance": thk,
                        "start_offset": x_abs - thk / 2.0,
                        "direction": "positive",
                        "operation": "join",
                        "targets": [bname],
                    }),
                )?;
            }
            params.insert("diameter_mm".into(), json!(span));
            params.insert("height_mm".into(), json!(h));
            (cname, bname, format!("防涡板 {span:.0}×{h:.0}"))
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
            control::progress(0.25, &format!("创建保温支撑圈 {id}：宽{ring_w:.0}×δ{ring_t:.0}"));
            let (_cid, cname, bname) = create_component(&format!("INSUL_RING_{ring_w:.0}x{ring_t:.0}"))?;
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
            (cname, bname, format!("保温圈 {ring_w:.0}×δ{ring_t:.0}"))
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
