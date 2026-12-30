//! 构件删除、关联开孔/组件清理与布局重排。

use super::*;

/// 删除原位编辑或移除附属件时留在父壳体上的布尔开孔特征；
/// 在 SolidCraft 宿主中对不存在的特征调用 `selection.delete` 会直接中止整次入口，
/// 因此先通过只读 `document.inspect(timeline=true)` 预检特征是否存在，不存在则记录警告并跳过。
pub(super) fn delete_opening_feature_best_effort(feature: u64) -> Result<(), PluginError> {
    if let Ok(inspect) = cmd(
        "document.inspect",
        json!({ "bodies": false, "timeline": true, "sketch_counts": false }),
    ) {
        if let Some(timeline) = inspect.get("timeline").and_then(Value::as_array) {
            let exists = timeline
                .iter()
                .any(|item| item.get("id").and_then(Value::as_u64) == Some(feature));
            if !exists {
                #[cfg(not(test))]
                crate::craft::plugin::log::log(
                    crate::craft::plugin::log::Level::Warn,
                    &format!("父壳体开孔特征 {feature} 已不存在，跳过删除"),
                );
                return Ok(());
            }
        }
    }
    match cmd(
        "selection.delete",
        json!({ "items": [{ "id": feature, "type": "feature" }] }),
    ) {
        Ok(_) => Ok(()),
        Err(err) => {
            let msg = format!("{err:?}");
            let missing = msg.contains("no feature")
                || msg.contains("not found")
                || msg.contains("不存在");
            if missing {
                #[cfg(not(test))]
                crate::craft::plugin::log::log(
                    crate::craft::plugin::log::Level::Warn,
                    &format!("父壳体开孔特征 {feature} 已不存在，跳过删除：{msg}"),
                );
                Ok(())
            } else {
                Err(err)
            }
        }
    }
}


/// 删除原位编辑前的旧组件；先通过只读 `component.list` 预检组件是否存在，
/// 若用户已在模型中手动删改过该组件，则记录警告并跳过删除，避免宿主中止整次修复重建。
pub(super) fn delete_old_component_best_effort(name: &str) -> Result<(), PluginError> {
    if let Ok(list) = cmd(
        "component.list",
        json!({ "compact": true, "bodies": false }),
    ) {
        if let Some(comps) = list.get("components").and_then(Value::as_array) {
            let exists = comps
                .iter()
                .any(|item| item.get("name").and_then(Value::as_str) == Some(name));
            if !exists {
                #[cfg(not(test))]
                crate::craft::plugin::log::log(
                    crate::craft::plugin::log::Level::Warn,
                    &format!("原位编辑旧组件 {name} 已不存在，跳过删除"),
                );
                return Ok(());
            }
        }
    }
    match cmd("component.delete", json!({ "component": name })) {
        Ok(_) => Ok(()),
        Err(err) => {
            let msg = format!("{err:?}");
            let missing = msg.contains("no component")
                || msg.contains("not found")
                || msg.contains("不存在");
            if missing {
                #[cfg(not(test))]
                crate::craft::plugin::log::log(
                    crate::craft::plugin::log::Level::Warn,
                    &format!("原位编辑旧组件 {name} 已不存在，跳过删除：{msg}"),
                );
                Ok(())
            } else {
                Err(err)
            }
        }
    }
}


/// 安全删除单个受管主构件或附属件（`pv-delete`）：
/// - 附属件：删除其 CAD 组件、父壳体开孔特征与关联焊缝；
/// - 主构件：若有挂靠附属件，需显式传入 `cascade_attachments: true` 才会级联删除，删后自动重排剩余串联布局。
pub fn delete_component(params: &Value) -> Result<Value, PluginError> {
    let id = params
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| invalid("id", "请填写要删除的构件 ID（可在结构树点击查看）"))?;
    let cascade = params
        .get("cascade_attachments")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let if_revision = params
        .get("if_revision")
        .filter(|v| !v.is_null())
        .map(|v| {
            v.as_u64()
                .ok_or_else(|| invalid("if_revision", "数据修订号应为非负整数"))
        })
        .transpose()?;

    let mut doc = store::open(if_revision)?;
    let a = doc.assembly_mut();

    if let Some(pos) = a.main_components.iter().position(|c| c.id == id) {
        let child_ids: Vec<String> = a
            .attachments
            .iter()
            .filter(|t| t.parent_id.as_deref() == Some(id))
            .map(|t| t.id.clone())
            .collect();
        if !child_ids.is_empty() && !cascade {
            return Err(invalid(
                "cascade_attachments",
                format!(
                    "主构件 {id} 下挂靠了 {} 件附属件（{}），请勾选 cascade_attachments=true 级联删除，或先删除附属件",
                    child_ids.len(),
                    child_ids.join("、")
                ),
            ));
        }
        let old_main = a.main_components.remove(pos);
        let mut deleted_comps = Vec::new();
        if !old_main.component.is_empty() {
            deleted_comps.push(old_main.component.clone());
        }
        let mut cascaded_atts = Vec::new();
        a.attachments.retain(|t| {
            if t.parent_id.as_deref() == Some(id) {
                if let Some(comp) = t.component.as_deref().filter(|s| !s.is_empty()) {
                    deleted_comps.push(comp.to_string());
                }
                cascaded_atts.push(t.id.clone());
                false
            } else {
                true
            }
        });
        a.welds.retain(|w| {
            if w.component_id.as_deref() == Some(id) {
                return false;
            }
            if let Some(ref aid) = w.attachment_id {
                if cascaded_atts.contains(aid) {
                    return false;
                }
            }
            if let Some(ref pair) = w.joint {
                if pair.iter().any(|p| p == id) {
                    return false;
                }
            }
            true
        });
        let has_remaining_main = !a.main_components.is_empty();
        let mut rev = store::save(&mut doc)?;
        for cname in &deleted_comps {
            delete_old_component_best_effort(cname)?;
        }
        let mut warnings: Vec<String> = Vec::new();
        if has_remaining_main {
            if let Err(err) = shell_head::sync_layout(&json!({})) {
                warnings.push(format!("删除主构件后自动重排失败，请手动执行「同步布局」：{err:?}"));
            }
            if let Ok(reloaded) = store::open(None) {
                rev = reloaded.data_revision;
            }
        }
        sync_host_parameters_best_effort();
        let mut resp = json!({
            "ok": true,
            "deleted_id": id,
            "deleted_kind": "main",
            "cascaded_attachments": cascaded_atts,
            "deleted_components": deleted_comps,
            "data_revision": rev,
        });
        if !warnings.is_empty() {
            resp["warnings"] = json!(warnings);
        }
        return Ok(resp);
    }

    if let Some(pos) = a.attachments.iter().position(|t| t.id == id) {
        let old_att = a.attachments.remove(pos);
        let orphaned_repads: Vec<String> = if old_att.kind == "nozzle_manhole" {
            old_att
                .params
                .get("tag")
                .and_then(Value::as_str)
                .map(|tag| {
                    a.attachments
                        .iter()
                        .filter(|t| {
                            t.kind == "repad"
                                && t.params
                                    .get("nozzle_tag")
                                    .and_then(Value::as_str)
                                    .map(|rt| rt.eq_ignore_ascii_case(tag))
                                    .unwrap_or(false)
                        })
                        .map(|t| t.id.clone())
                        .collect()
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        if let Some(feature) = old_att.params.get("opening_feature").and_then(Value::as_u64) {
            let _ = delete_opening_feature_best_effort(feature);
        }
        a.welds.retain(|w| w.attachment_id.as_deref() != Some(id));
        let comp = old_att.component.clone().filter(|s| !s.is_empty());
        let rev = store::save(&mut doc)?;
        if let Some(ref cname) = comp {
            delete_old_component_best_effort(cname)?;
        }
        let mut resp = json!({
            "ok": true,
            "deleted_id": id,
            "deleted_kind": "attachment",
            "deleted_components": comp.into_iter().collect::<Vec<_>>(),
            "data_revision": rev,
        });
        if !orphaned_repads.is_empty() {
            if let Some(obj) = resp.as_object_mut() {
                obj.insert("orphaned_repads".into(), json!(orphaned_repads));
            }
        }
        return Ok(resp);
    }

    Err(invalid("id", format!("未找到要删除的受管构件 ID：{id}")))
}

