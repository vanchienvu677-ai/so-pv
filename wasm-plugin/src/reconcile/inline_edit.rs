//! 面板表格双击与表单内联编辑路由及 UI 值解包。

use super::*;
use crate::topology;

/// 解包宿主 `UiValue` 标签（`{"text":"1500"}` / `{"number":150}` / `{"integer":150}` / `{"flag":true}`）。
pub(super) fn ui_scalar(v: &Value) -> Value {
    if let Some(obj) = v.as_object() {
        if let Some(t) = obj.get("text").or_else(|| obj.get("geometry-ref")) {
            return t.clone();
        }
        if let Some(n) = obj.get("number").or_else(|| obj.get("integer")) {
            return n.clone();
        }
        if let Some(b) = obj.get("flag") {
            return b.clone();
        }
    }
    v.clone()
}


pub(super) fn ui_text(v: &Value) -> Option<String> {
    match ui_scalar(v) {
        Value::String(s) => Some(s.trim().to_string()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}


/// 从事件参数中提取列名：优先 `column`/`field`，其次列路径（如 `/nozzles/dn`）；表绑定 `/nozzles` 本身不是列。
pub(super) fn inline_edit_column(params: &Value) -> Option<String> {
    let explicit = params
        .get("column")
        .or_else(|| params.get("field"))
        .and_then(Value::as_str);
    let from_path = params.get("path").and_then(Value::as_str).and_then(|p| {
        let trimmed = p.trim_end_matches('/');
        if trimmed == "/nozzles" {
            return None;
        }
        trimmed.rsplit('/').next()
    });
    explicit
        .or(from_path)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase)
}


/// 解析带单位或前缀的数值字符串（如 `"DN150"`、`"1600.0 mm"`、`"1.6 m"`、`"160 cm"`、`150`），统一换算为 mm / 度。
pub(super) fn parse_mm_value(v: &Value) -> Option<f64> {
    let v = ui_scalar(v);
    if let Some(n) = v.as_f64() {
        return Some(n);
    }
    let s = v.as_str()?.trim();
    let lower = s.to_ascii_lowercase();
    if let Some(body) = lower.strip_suffix("mm") {
        return body.trim().parse::<f64>().ok();
    }
    if let Some(body) = lower.strip_suffix("cm") {
        return body.trim().parse::<f64>().ok().map(|x| x * 10.0);
    }
    if let Some(body) = lower.strip_suffix('m') {
        return body.trim().parse::<f64>().ok().map(|x| x * 1000.0);
    }
    let cleaned = s
        .trim_start_matches("DN")
        .trim_start_matches("dn")
        .trim_end_matches('°')
        .trim();
    cleaned.parse::<f64>().ok()
}


/// 处理右侧面板 `/nozzles` 表格内联编辑（`on_edit: pv-sync`）或编辑表单 change：
/// 将用户修改的 DN / 方位角 / 轴向坐标 / 位号写回对应管口或人孔并触发原位重建与二次级联。
/// 轴向坐标按整机绝对坐标（卧式 X / 立式 Z）解析后折算为相对父件 `left_tl` 的距离。
pub fn apply_inline_nozzle_edit(params: &Value) -> Result<Option<Value>, PluginError> {
    let Some(row_id) = params.get("row").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let Some(col) = inline_edit_column(params) else {
        return Ok(None);
    };
    let new_val = params.get("value").or_else(|| params.get("new_value"));
    let Some(new_val) = new_val.filter(|v| !v.is_null()) else {
        return Ok(None);
    };

    let Some((is_manhole, mut req_map, parent_is_head, slot_start, slot_len)) = store::with_document(|doc| {
        let doc = doc?;
        let a = doc.assembly()?;
        let att = a
            .attachments
            .iter()
            .find(|t| t.id == row_id && t.kind == "nozzle_manhole")?;
        let is_manhole = att.params.get("is_manhole").and_then(Value::as_bool) == Some(true);
        let mut req_map = att.params.clone();
        if let Some(ref pid) = att.parent_id {
            req_map.insert("parent_id".into(), json!(pid));
        }
        req_map.insert("edit_id".into(), json!(row_id));
        for k in ["body", "component_name", "if_revision", "opening_feature", "dirty"] {
            req_map.remove(k);
        }
        let was_cut = matches!(
            req_map.get("opening").and_then(Value::as_str),
            Some("cut") | Some("pending")
        );
        req_map.insert("cut_opening".into(), json!(was_cut));
        req_map.remove("opening");
        let parent_is_head = att
            .parent_id
            .as_deref()
            .and_then(|pid| a.main_components.iter().find(|c| c.id == pid))
            .map(|c| is_head_kind(&c.kind))
            .unwrap_or(false);
        let slot = att
            .parent_id
            .as_deref()
            .and_then(|pid| topology::layout(&a.main_components).ok().and_then(|slots| slots.into_iter().find(|s| s.id == pid)));
        let (slot_start, slot_len) = slot.map(|s| (s.start_mm, s.length_mm)).unwrap_or((0.0, 0.0));
        Some((is_manhole, req_map, parent_is_head, slot_start, slot_len))
    })?
    else {
        return Ok(None);
    };

    match col.as_str() {
        "dn" => {
            let dn = parse_mm_value(new_val)
                .ok_or_else(|| invalid("value", "公称直径 DN 必须为有效数值（如 150 或 DN150）"))?;
            req_map.insert("dn".into(), json!(dn));
            req_map.remove("pipe_od_mm");
        }
        "angle" | "angle_deg" => {
            let ang = parse_mm_value(new_val)
                .ok_or_else(|| invalid("value", "方位角必须为有效数值（0~360）"))?;
            req_map.insert("angle_deg".into(), json!(ang));
        }
        "axial" | "axial_pos_mm" => {
            if parent_is_head {
                return Err(invalid(
                    "value",
                    "封头管口不支持在表格中直接修改轴向坐标，请点击「编辑」在表单中调整偏心距 radial_offset_mm",
                ));
            }
            let ax = parse_mm_value(new_val)
                .ok_or_else(|| invalid("value", "轴向坐标必须为有效毫米数值"))?;
            let rel = inline_axial_to_left_tl(ax, slot_start, slot_len)?;
            req_map.insert("axial_ref".into(), json!("left_tl"));
            req_map.insert("axial_pos_mm".into(), json!(rel));
        }
        "tag" => {
            let tag = ui_text(new_val)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| invalid("value", "管口代号不能为空"))?;
            req_map.insert("tag".into(), json!(tag));
        }
        _ => return Ok(None),
    }

    let req = Value::Object(req_map);
    let reply = if is_manhole {
        execute_insert("insert-manhole", &req, manhole::insert)?
    } else {
        execute_insert("insert-nozzle", &req, nozzle::insert_nozzle)?
    };
    Ok(Some(reply))
}


/// 右侧面板 `/nozzles` 表格事件入口（`on_edit: pv-sync`）：
/// 宿主双击行只发 `{event:"edit", path:"/nozzles", row, value:null}`（不带列名与新值），
/// 此时把该管口当前 tag/dn/angle/axial 记入面板 `/edit/*` 编辑表单并记住行 ID；
/// 若事件自带列路径与值，则直接执行内联编辑。
pub fn handle_nozzle_table_event(params: &Value) -> Result<Option<Value>, PluginError> {
    let Some(row_id) = params
        .get("row")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
    else {
        return Ok(None);
    };
    let has_value = params.get("value").is_some_and(|v| !v.is_null());
    if has_value && inline_edit_column(params).is_some() {
        return apply_inline_nozzle_edit(params);
    }
    let Some((entry, fields)) = store::with_document(|doc| {
        let doc = doc?;
        let a = doc.assembly()?;
        let att = a
            .attachments
            .iter()
            .find(|t| t.id == row_id && t.kind == "nozzle_manhole")?;
        let is_manhole = att.params.get("is_manhole").and_then(Value::as_bool) == Some(true);
        let entry = if is_manhole { "insert-manhole" } else { "insert-nozzle" };
        let tag = att
            .params
            .get("tag")
            .and_then(Value::as_str)
            .unwrap_or(&att.id)
            .to_string();
        let dn = att.params.get("dn").and_then(Value::as_f64).unwrap_or(0.0);
        let angle = att
            .params
            .get("angle_deg")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let slots = topology::layout(&a.main_components).unwrap_or_default();
        let axial = topology::attachment_target(&a.orientation, att, &slots, &a.origin_mm)
            .or_else(|| {
                if a.orientation.eq_ignore_ascii_case("vertical") {
                    att.params.get("abs_z_mm").or_else(|| att.params.get("abs_x_mm"))
                } else {
                    att.params.get("abs_x_mm")
                }
                .and_then(Value::as_f64)
            })
            .unwrap_or(0.0);
        Some((
            entry,
            json!({ "tag": tag, "dn": dn, "angle": angle, "axial": axial }),
        ))
    })?
    else {
        return Ok(None);
    };
    store::pref_set_str("panel_edit_row", &row_id);
    Ok(Some(json!({
        "ok": true,
        "action": "edit_row",
        "row": row_id,
        "entry": entry,
        "fields": fields,
    })))
}


/// 面板 `/edit/*` 编辑表单 change 事件落盘：按记住的行 ID（或唯一管口）应用内联编辑。
pub fn apply_nozzle_form_change(path: &str, value: &Value) -> Result<Option<Value>, PluginError> {
    let col = path
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if !matches!(
        col.as_str(),
        "tag" | "dn" | "angle" | "angle_deg" | "axial" | "axial_pos_mm"
    ) {
        return Ok(None);
    }
    let target = store::pref_get_str("panel_edit_row")
        .or_else(|| store::pref_get_str("last_selected_row"))
        .filter(|r| !r.trim().is_empty())
        .or_else(|| {
            store::with_document(|doc| {
                let a = doc?.assembly()?;
                let mut nozzles = a
                    .attachments
                    .iter()
                    .filter(|t| t.kind == "nozzle_manhole");
                let first = nozzles.next()?;
                if nozzles.next().is_none() {
                    Some(first.id.clone())
                } else {
                    None
                }
            })
            .ok()
            .flatten()
        });
    let Some(target) = target else {
        return Err(invalid(
            "row",
            "未找到当前编辑的管口：请先双击管口清单中的一行载入编辑表单",
        ));
    };
    let synth = json!({
        "row": target,
        "column": col,
        "value": value,
    });
    let Some(reply) = apply_inline_nozzle_edit(&synth)? else {
        return Ok(None);
    };
    store::pref_set_str("panel_edit_row", &target);
    let mut out = reply;
    if let Some(obj) = out.as_object_mut() {
        obj.insert("action".into(), json!("inline_edit"));
        obj.insert("row".into(), json!(target));
        obj.insert("column".into(), json!(col));
    }
    Ok(Some(out))
}


/// 面板表格显示的整机绝对轴向坐标 → 相对父件 `left_tl` 距离（允许 0.5 mm 浮点容差）。
pub(super) fn inline_axial_to_left_tl(ax: f64, slot_start: f64, slot_len: f64) -> Result<f64, PluginError> {
    let rel = ax - slot_start;
    if rel < -0.5 || rel > slot_len + 0.5 {
        return Err(invalid(
            "axial_pos_mm",
            format!(
                "轴向位置需在父件 0 ~ {:.1} mm 范围内（整机绝对坐标 {:.1} ~ {:.1}）",
                slot_len,
                slot_start,
                slot_start + slot_len
            ),
        ));
    }
    Ok(rel.clamp(0.0, slot_len))
}

