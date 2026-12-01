//! 立式容器支座三件套 —— `insert-vertical-support`：
//! 1. 耳式支座（`ear_lug`，NB/T 47065.3-2018 B1~B8 / C1~C7）
//! 2. 裙式支座（`skirt`，NB/T 47065 / HG/T 20582，含底环板与可选检查孔 SM）
//! 3. 支腿支座（`leg`，NB/T 47065.2-2018，3/4 根钢管支腿 + 底板）
//!
//! 注：主轴沿世界 X 轴串联建模，立式支座按设备主轴同轴/均布生成，
//! 方便与现有卧式/立式筒节、封头、锥段无缝衔接。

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
struct VerticalSupportInput {
    parent_id: String,
    support_type: String,
    // 耳座参数
    #[serde(default)]
    ear_model: Option<String>,
    #[serde(default)]
    count: Option<u32>,
    #[serde(default)]
    start_angle_deg: Option<f64>,
    #[serde(default)]
    axial_pos_mm: Option<f64>,
    #[serde(default)]
    axial_ref: Option<String>,
    // 裙座参数
    #[serde(default)]
    skirt_length_mm: Option<f64>,
    #[serde(default)]
    skirt_thickness_mm: Option<f64>,
    #[serde(default)]
    base_ring_width_mm: Option<f64>,
    #[serde(default)]
    base_ring_thickness_mm: Option<f64>,
    #[serde(default)]
    direction: Option<String>,
    #[serde(default)]
    with_access_hole: Option<bool>,
    // 支腿参数
    #[serde(default)]
    leg_od_mm: Option<f64>,
    #[serde(default)]
    leg_length_mm: Option<f64>,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    if_revision: Option<u64>,
}

/// 在 YZ 平面画一个以 (r_in..r_out, angle) 为中心的矩形板并沿 +X 拉伸。
fn radial_box_yz(
    sk_name: &str,
    r_in: f64,
    r_out: f64,
    half_tangential: f64,
    angle_deg: f64,
    x_start: f64,
    x_len: f64,
    operation: &str,
    body: &str,
) -> Result<(), PluginError> {
    let d = radial_dir(angle_deg); // [0, cos a, -sin a]
    let t = [0.0, d[2], -d[1]]; // 切向单位向量
    let pt = |r: f64, s: f64| [d[1] * r + t[1] * s, d[2] * r + t[2] * s];
    let pts = vec![
        pt(r_in, -half_tangential),
        pt(r_out, -half_tangential),
        pt(r_out, half_tangential),
        pt(r_in, half_tangential),
    ];
    cmd("sketch.create", json!({ "plane": "YZ", "name": sk_name }))?;
    cmd("sketch.line", json!({ "points": pts, "closed": true }))?;
    let mut args = json!({
        "sketch": sk_name,
        "distance": x_len,
        "direction": "positive",
        "operation": operation,
    });
    if operation == "new" {
        args["body_name"] = json!(body);
    } else {
        args["targets"] = json!([body]);
    }
    if x_start.abs() > 1e-9 {
        args["start_offset"] = json!(x_start);
    }
    cmd("solid.extrude", args)?;
    Ok(())
}

pub fn insert(raw: &Value) -> Result<Value, PluginError> {
    let input: VerticalSupportInput = serde_json::from_value(raw.clone())
        .map_err(|e| invalid("input", format!("参数解析失败：{e}")))?;

    let stype = input.support_type.trim().to_ascii_lowercase();
    if !matches!(stype.as_str(), "ear_lug" | "skirt" | "leg") {
        return Err(invalid(
            "support_type",
            "立式支座类型只能是 ear_lug（耳座）/ skirt（裙座）/ leg（支腿）",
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
            return Err(invalid(
                "parent_id",
                "立式支座当前只支持挂在筒节（shell）上",
            ));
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

    let r_out = di / 2.0 + t_shell;
    let grade = input.material.as_deref().unwrap_or("Q235B");
    let host_material = catalog::host_material(grade)?;
    let axial_ref = input.axial_ref.as_deref().unwrap_or("left_tl").to_string();
    let axial_pos = input.axial_pos_mm.unwrap_or(slot.length_mm * 0.5);
    let x_abs = if axial_ref == "right_tl" {
        slot.end_mm() - axial_pos
    } else {
        slot.start_mm + axial_pos
    };
    let preview = store::is_preview();

    let id = doc.next_id(&stype);
    let mut params = Map::new();
    params.insert("support_type".into(), json!(stype));
    params.insert("axial_ref".into(), json!(axial_ref));
    params.insert("axial_pos_mm".into(), json!(axial_pos));
    params.insert("abs_x_mm".into(), json!(x_abs));
    params.insert("shell_od_mm".into(), json!(2.0 * r_out));
    params.insert("material".into(), json!(grade));

    let (comp_name, body, summary_spec) = match stype.as_str() {
        "ear_lug" => {
            let model = input
                .ear_model
                .as_deref()
                .unwrap_or("B6")
                .trim()
                .to_ascii_uppercase();
            let count = input.count.unwrap_or(4);
            if !(2..=8).contains(&count) {
                return Err(invalid("count", "耳式支座数量需在 2 ~ 8 个之间"));
            }
            let start_ang = input.start_angle_deg.unwrap_or(45.0);
            let dims = catalog::ear_lug_dims(&model);
            control::progress(0.2, &format!("创建耳式支座 {id}：{count}×{model}"));
            let (comp_id, cname, bname) = create_component(&format!("EAR_{model}_x{count}"))?;

            let mut first = true;
            for i in 0..count {
                let ang = (start_ang + (360.0 / count as f64) * (i as f64)) % 360.0;
                let pad_op = if first { "new" } else { "join" };
                radial_box_yz(
                    &format!("Sk_EarPad_{comp_id}_{i}"),
                    r_out - 2.0,
                    r_out + dims.pad_thk_mm,
                    dims.base_width_mm * 0.6,
                    ang,
                    x_abs - dims.base_thk_mm / 2.0,
                    dims.base_thk_mm,
                    pad_op,
                    &bname,
                )?;
                first = false;
                radial_box_yz(
                    &format!("Sk_EarBase_{comp_id}_{i}"),
                    r_out + dims.pad_thk_mm - 1.0,
                    r_out + dims.base_depth_mm,
                    dims.base_width_mm / 2.0,
                    ang,
                    x_abs - dims.base_thk_mm / 2.0,
                    dims.base_thk_mm,
                    "join",
                    &bname,
                )?;
                if !preview {
                    // 用标准筋板厚度生成单片简化筋板。
                    radial_box_yz(
                        &format!("Sk_EarWeb_{comp_id}_{i}"),
                        r_out + dims.pad_thk_mm - 1.0,
                        r_out + dims.base_depth_mm * 0.85,
                        dims.web_thk_mm / 2.0,
                        ang,
                        x_abs + dims.base_thk_mm / 2.0 - 1.0,
                        dims.height_mm,
                        "join",
                        &bname,
                    )?;
                }
            }
            params.insert("ear_model".into(), json!(model));
            params.insert("count".into(), json!(count));
            params.insert("start_angle_deg".into(), json!(start_ang));
            params.insert("base_width_mm".into(), json!(dims.base_width_mm));
            params.insert("base_depth_mm".into(), json!(dims.base_depth_mm));
            params.insert("base_thickness_mm".into(), json!(dims.base_thk_mm));
            params.insert("web_thickness_mm".into(), json!(dims.web_thk_mm));
            params.insert("pad_thickness_mm".into(), json!(dims.pad_thk_mm));
            params.insert("standard".into(), json!("NB/T 47065.3-2018"));
            (cname, bname, format!("{count}×{model}"))
        }
        "skirt" => {
            let sk_len = input.skirt_length_mm.unwrap_or(2000.0);
            let sk_thk = input.skirt_thickness_mm.unwrap_or(t_shell.max(12.0));
            let br_w = input.base_ring_width_mm.unwrap_or(180.0);
            let br_t = input.base_ring_thickness_mm.unwrap_or(28.0);
            let dir = input
                .direction
                .as_deref()
                .unwrap_or("-X")
                .to_ascii_uppercase();
            let with_hole = input.with_access_hole.unwrap_or(true);
            if !(300.0..=10000.0).contains(&sk_len) {
                return Err(invalid(
                    "skirt_length_mm",
                    "裙座高度需在 300 ~ 10000 mm 之间",
                ));
            }
            let x0 = if dir == "+X" {
                slot.end_mm()
            } else {
                slot.start_mm - sk_len
            };
            control::progress(0.2, &format!("创建裙座 {id}：DN{di:.0} × H{sk_len:.0}"));
            let (_comp_id, cname, bname) = create_component(&format!("SKIRT_DN{di:.0}"))?;

            // 1) 裙座筒体
            cmd(
                "solid.cylinder",
                json!({
                    "radius": r_out,
                    "height": sk_len,
                    "base": [x0, 0.0, 0.0],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "new",
                    "body_name": bname,
                }),
            )?;
            cmd(
                "solid.cylinder",
                json!({
                    "radius": (r_out - sk_thk).max(50.0),
                    "height": sk_len + 20.0,
                    "base": [x0 - 10.0, 0.0, 0.0],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "cut",
                    "targets": [bname],
                }),
            )?;

            if !preview {
                // 2) 基础环板
                let br_x = if dir == "+X" { x0 + sk_len - br_t } else { x0 };
                let br_body = format!("{bname}_base");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": r_out + br_w * 0.65,
                        "height": br_t,
                        "base": [br_x, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "new",
                        "body_name": br_body,
                    }),
                )?;
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": (r_out - sk_thk - br_w * 0.35).max(50.0),
                        "height": br_t + 20.0,
                        "base": [br_x - 10.0, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "cut",
                        "targets": [br_body],
                    }),
                )?;
                cmd(
                    "solid.combine",
                    json!({
                        "target": bname,
                        "tools": [br_body],
                        "operation": "join",
                        "keep_tools": false,
                    }),
                )?;

                // 3) 检查孔 SM（DN500 穿通）
                if with_hole && sk_len >= 900.0 {
                    let hole_x = x0 + sk_len * 0.5;
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": 250.0,
                            "height": r_out * 1.4,
                            "base": [hole_x, 0.0, 0.0],
                            "axis": [0.0, 1.0, 0.0],
                            "operation": "cut",
                            "targets": [bname],
                        }),
                    )?;
                }
            }
            params.insert("skirt_length_mm".into(), json!(sk_len));
            params.insert("skirt_thickness_mm".into(), json!(sk_thk));
            params.insert("base_ring_width_mm".into(), json!(br_w));
            params.insert("base_ring_thickness_mm".into(), json!(br_t));
            params.insert("direction".into(), json!(dir));
            params.insert("with_access_hole".into(), json!(with_hole));
            params.insert("standard".into(), json!("NB/T 47065 / HG/T 20582"));
            (cname, bname, format!("裙座 H={sk_len:.0}×δ{sk_thk:.0}"))
        }
        "leg" => {
            let count = input.count.unwrap_or(4);
            if !(3..=6).contains(&count) {
                return Err(invalid("count", "支腿数量需在 3 ~ 6 根之间"));
            }
            let leg_od = input.leg_od_mm.unwrap_or(114.3);
            let leg_len = input.leg_length_mm.unwrap_or(1200.0);
            let start_ang = input.start_angle_deg.unwrap_or(45.0);
            let dir = input
                .direction
                .as_deref()
                .unwrap_or("-X")
                .to_ascii_uppercase();
            let x0 = if dir == "+X" {
                slot.end_mm() - 250.0
            } else {
                slot.start_mm - leg_len + 250.0
            };
            control::progress(
                0.2,
                &format!("创建支腿 {id}：{count}×Ø{leg_od:.0}×L{leg_len:.0}"),
            );
            let (_comp_id, cname, bname) = create_component(&format!("LEG_x{count}"))?;

            let mut first = true;
            for i in 0..count {
                let ang = (start_ang + (360.0 / count as f64) * (i as f64)) % 360.0;
                let d = radial_dir(ang);
                let r_leg = r_out + leg_od * 0.35;
                let base_pt = [x0, d[1] * r_leg, d[2] * r_leg];
                if first {
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": leg_od / 2.0,
                            "height": leg_len,
                            "base": base_pt,
                            "axis": [1.0, 0.0, 0.0],
                            "operation": "new",
                            "body_name": bname,
                        }),
                    )?;
                    first = false;
                } else {
                    let leg_i = format!("{bname}_{i}");
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": leg_od / 2.0,
                            "height": leg_len,
                            "base": base_pt,
                            "axis": [1.0, 0.0, 0.0],
                            "operation": "new",
                            "body_name": leg_i,
                        }),
                    )?;
                    cmd(
                        "solid.combine",
                        json!({
                            "target": bname,
                            "tools": [leg_i],
                            "operation": "join",
                            "touching": "one_body",
                            "keep_tools": false,
                        }),
                    )?;
                }
            }
            params.insert("count".into(), json!(count));
            params.insert("leg_od_mm".into(), json!(leg_od));
            params.insert("leg_length_mm".into(), json!(leg_len));
            params.insert("start_angle_deg".into(), json!(start_ang));
            params.insert("standard".into(), json!("NB/T 47065.2-2018"));
            (cname, bname, format!("{count}×Ø{leg_od:.0} L={leg_len:.0}"))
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
        kind: "vertical_support".into(),
        parent_id: Some(input.parent_id.clone()),
        component: Some(comp_name.clone()),
        params,
        extra: Map::new(),
    });

    let (revision, _) = store::commit_or_preview(&mut doc)?;
    Ok(json!({
        "ok": true,
        "preview": preview,
        "kind": "vertical_support",
        "support_type": stype,
        "id": id,
        "parent_id": input.parent_id,
        "component": comp_name,
        "body": body,
        "spec": summary_spec,
        "data_revision": revision,
    }))
}
