//! 立式/卧式坐标朝向转换与组件旋转辅助。

use super::*;

/// 将卧式 `+X` 坐标系下的开孔圆柱参数（`base` 与 `axis`）绕 Y 轴旋转 `-90°` 映射至立式 `+Z` 坐标系：
/// `(x, y, z) -> (-z, y, x)`。
pub(super) fn rotate_opening_args_to_vertical(args: &mut Value) {
    for key in ["base", "axis"] {
        if let Some(arr) = args.get_mut(key).and_then(Value::as_array_mut) {
            if arr.len() == 3 {
                if let (Some(x), Some(y), Some(z)) =
                    (arr[0].as_f64(), arr[1].as_f64(), arr[2].as_f64())
                {
                    arr[0] = json!(-z);
                    arr[1] = json!(y);
                    arr[2] = json!(x);
                }
            }
        }
    }
}


pub(super) fn is_vertical_assembly() -> bool {
    store::with_document(|doc| {
        doc.and_then(|d| d.assembly())
            .map(|a| a.orientation.eq_ignore_ascii_case("vertical"))
            .unwrap_or(false)
    })
    .unwrap_or(false)
}


/// 将立式容器经过 -90° Y 轴旋转后的主构件/附属件 `+X` 坐标同步写入 `start_z_mm` / `abs_z_mm`，
/// 保证后续 `pv-sync` 重排、干涉检查与右侧面板标高一致。返回是否发生了字段补写。
pub fn sync_vertical_z_metadata(doc: &mut Document) -> bool {
    let mut changed = false;
    let a = doc.assembly_mut();
    for mc in &mut a.main_components {
        if mc.params.get("start_z_mm").is_none() {
            if let Some(sx) = mc.params.get("start_x_mm").and_then(|v| v.as_f64()) {
                mc.params.insert("start_z_mm".into(), json!(sx));
                changed = true;
            }
        }
    }
    for att in &mut a.attachments {
        if att.params.get("abs_z_mm").is_none() {
            if let Some(ax) = att.params.get("abs_x_mm").and_then(|v| v.as_f64()) {
                att.params.insert("abs_z_mm".into(), json!(ax));
                if att.params.get("elevation_datum").is_none() {
                    att.params
                        .insert("elevation_datum".into(), json!("vessel_base"));
                    if att.parent_id.is_some() && att.params.get("axial_pos_mm").is_some() {
                        att.params.insert("elevation_auto".into(), json!(true));
                    }
                }
                if att.params.get("elevation_mm").is_none() {
                    att.params.insert("elevation_mm".into(), json!(ax));
                }
                changed = true;
            }
        }
    }
    changed
}


/// 将指定组件列表（或兜底单实体）绕 Y 轴旋转 `angle_deg`（立式为 `-90°`，卧式恢复为 `+90°`）。
pub(super) fn rotate_components_by_y(comp_names: &[String], fallback_body: Option<&str>, angle_deg: f64) -> Result<bool, PluginError> {
    let mut rotated_any = false;
    if !comp_names.is_empty() {
        if let Ok(list) = cmd("component.list", json!({ "compact": true, "bodies": true })) {
            if let Some(arr) = list.get("components").and_then(Value::as_array) {
                for cname in comp_names {
                    if let Some(bodies) = arr
                        .iter()
                        .find(|item| item.get("name").and_then(Value::as_str) == Some(cname))
                        .and_then(|item| item.get("bodies").and_then(Value::as_array))
                    {
                        let brefs: Vec<&str> = bodies.iter().filter_map(Value::as_str).collect();
                        if !brefs.is_empty() {
                            let _ = cmd("component.activate", json!({ "component": cname }));
                            if (angle_deg + 90.0).abs() < 1e-6 {
                                cad_ops::rotate_vertical_bodies(&brefs)?;
                            } else {
                                cmd(
                                    "solid.move",
                                    json!({
                                        "bodies": brefs,
                                        "origin": [0.0, 0.0, 0.0],
                                        "axis": [0.0, 1.0, 0.0],
                                        "angle": angle_deg,
                                    }),
                                )?;
                            }
                            rotated_any = true;
                        }
                    }
                }
                if rotated_any {
                    let _ = cmd("component.activate", json!({ "component": 0 }));
                }
            }
        }
    }

    if !rotated_any {
        if let Some(body) = fallback_body.filter(|s| !s.is_empty()) {
            if let Some(cname) = comp_names.first() {
                let _ = cmd("component.activate", json!({ "component": cname }));
            }
            if (angle_deg + 90.0).abs() < 1e-6 {
                cad_ops::rotate_vertical_bodies(&[body])?;
            } else {
                cmd(
                    "solid.move",
                    json!({
                        "bodies": [body],
                        "origin": [0.0, 0.0, 0.0],
                        "axis": [0.0, 1.0, 0.0],
                        "angle": angle_deg,
                    }),
                )?;
            }
            if !comp_names.is_empty() {
                let _ = cmd("component.activate", json!({ "component": 0 }));
            }
            rotated_any = true;
        }
    }
    Ok(rotated_any)
}


/// 供批量管口等入口复用的立式姿态旋转辅助函数（+X → +Z，绕 Y 轴 -90°）。
pub fn rotate_components_to_vertical(
    comp_names: &[String],
    fallback_body: Option<&str>,
) -> Result<bool, PluginError> {
    rotate_components_by_y(comp_names, fallback_body, -90.0)
}


/// 整机卧式 ↔ 立式安全切换：统一旋转全部受管几何实体，并同步更新元数据标高字段。
pub fn switch_orientation(doc: &mut Document, target: &str) -> Result<usize, PluginError> {
    let current = doc
        .assembly()
        .map(|a| a.orientation.clone())
        .unwrap_or_else(|| "horizontal".into());
    if current.eq_ignore_ascii_case(target) {
        return Ok(0);
    }
    let to_vert = target.eq_ignore_ascii_case("vertical");
    let angle = if to_vert { -90.0 } else { 90.0 };

    let mut comp_names: Vec<String> = Vec::new();
    if let Some(a) = doc.assembly() {
        for mc in &a.main_components {
            if !mc.component.is_empty() && !comp_names.contains(&mc.component) {
                comp_names.push(mc.component.clone());
            }
        }
        for att in &a.attachments {
            if let Some(comp) = att.component.as_deref().filter(|s| !s.is_empty()) {
                if !comp_names.iter().any(|s| s == comp) {
                    comp_names.push(comp.to_string());
                }
            }
        }
    }
    if !comp_names.is_empty() {
        rotate_components_by_y(&comp_names, None, angle)?;
    }

    let a = doc.assembly_mut();
    a.orientation = if to_vert {
        "vertical".into()
    } else {
        "horizontal".into()
    };
    if to_vert {
        sync_vertical_z_metadata(doc);
    } else {
        for mc in &mut a.main_components {
            mc.params.remove("start_z_mm");
        }
        for att in &mut a.attachments {
            att.params.remove("abs_z_mm");
            att.params.remove("elevation_mm");
            att.params.remove("elevation_datum");
            att.params.remove("elevation_auto");
        }
    }
    Ok(comp_names.len())
}


/// 若当前装配为立式（vertical），将刚在标准 +X 坐标系中建好的构件全部实体绕 Y 轴旋转 -90°（+X → +Z），
/// 并在正式运行模式下同步写回立式标高字段 `start_z_mm` / `abs_z_mm`。
pub(super) fn apply_vertical_orientation_if_needed(reply: &mut Value, preview: bool) -> Result<(), PluginError> {
    let skip_rotation = reply
        .as_object_mut()
        .and_then(|obj| obj.remove("skip_vertical_rotation"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if skip_rotation {
        return Ok(());
    }
    if !is_vertical_assembly() {
        return Ok(());
    }
    let snap = store::load()?;
    let Some(mut doc) = snap.document else {
        return Ok(());
    };

    // 收集本次新建/重建关联的全部组件名（兼顾单组件、管束 bundle_name 与成对鞍座 ids）。
    let mut comp_names: Vec<String> = Vec::new();
    let mut push_comp = |name: &str| {
        if !name.is_empty() && !comp_names.iter().any(|s| s == name) {
            comp_names.push(name.to_string());
        }
    };
    if let Some(c) = reply.get("component").and_then(Value::as_str) {
        push_comp(c);
    }
    if let Some(c) = reply.get("bundle_name").and_then(Value::as_str) {
        push_comp(c);
    }
    if let (Some(a), Some(ids)) = (doc.assembly(), reply.get("ids").and_then(Value::as_array)) {
        for id in ids.iter().filter_map(Value::as_str) {
            if let Some(mc) = a.main_components.iter().find(|c| c.id == id) {
                push_comp(&mc.component);
            }
            if let Some(att) = a.attachments.iter().find(|t| t.id == id) {
                if let Some(comp) = att.component.as_deref() {
                    push_comp(comp);
                }
            }
        }
    }

    let fallback_body = reply.get("body").and_then(Value::as_str);
    rotate_components_to_vertical(&comp_names, fallback_body)?;

    if !preview && sync_vertical_z_metadata(&mut doc) {
        let rev = store::save(&mut doc)?;
        reply["data_revision"] = json!(rev);
    }
    Ok(())
}

