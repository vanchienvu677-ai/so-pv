//! `storage@0.1` 文档存储、宿主命令调用与错误辅助。

use crate::craft::plugin::commands;
use crate::craft::plugin::types::{CommandFailure, FieldFailure, PluginError};
use env_schema::{EnvProjectDoc, SCHEMA_VERSION};
use serde_json::{json, Value};

pub fn invalid(field: &str, message: impl Into<String>) -> PluginError {
    PluginError::InvalidInput(FieldFailure {
        field: field.into(),
        reason: message.into(),
    })
}

pub fn failed(message: impl Into<String>) -> PluginError {
    PluginError::CommandFailed(CommandFailure {
        command: "so-env".into(),
        reason: message.into(),
    })
}

/// 执行宿主建模/查询命令并解析 JSON 返回值。
pub fn cmd(id: &str, params: Value) -> Result<Value, PluginError> {
    let raw = params.to_string();
    let reply = commands::run(id, &raw)?;
    if reply.trim().is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_str(&reply)
        .map_err(|e| failed(format!("命令 {id} 返回 JSON 解析失败：{e}")))
}

/// 读取当前设计中持久化的 `EnvProjectDoc`。
pub fn load_doc() -> Result<Option<EnvProjectDoc>, PluginError> {
    let reply = cmd("storage.get", json!({}))?;
    let Some(doc_val) = reply.get("document").filter(|v| !v.is_null()) else {
        return Ok(None);
    };
    let doc: EnvProjectDoc = serde_json::from_value(doc_val.clone())
        .map_err(|e| invalid("storage", format!("已存环保非标槽数据解析失败：{e}")))?;
    Ok(Some(doc))
}

/// 写入并递增 `data_revision`。
pub fn save_doc(doc: &mut EnvProjectDoc) -> Result<(), PluginError> {
    doc.schema_version = SCHEMA_VERSION;
    doc.data_revision = doc.data_revision.saturating_add(1);
    let _ = cmd(
        "storage.set",
        json!({
            "document": doc,
        }),
    )?;
    Ok(())
}
