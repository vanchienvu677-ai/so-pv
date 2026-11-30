//! 存储层：`storage@0.1` 主文档的读取、写入与修订号校验。
//!
//! 约定：
//! - 读：`storage.get` 返回 `{document, format, ...}`；`document` 为空表示该设计还没有本插件数据。
//! - 写：`storage.set` 整篇替换，一次 undone 编辑；写入前必须校验 `if_revision`。
//! - 只读保护：`format` 高于当前实现时拒绝写入，交给宿主提示升级插件。

use crate::error::{failed, invalid};
use crate::schema::{Document, DATA_FORMAT};
use crate::craft::plugin::commands;
use crate::craft::plugin::types::PluginError;
use serde_json::{json, Value};

pub fn cmd(name: &str, args: Value) -> Result<Value, PluginError> {
    let raw = commands::run(name, &args.to_string())?;
    if raw.trim().is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(&raw).map_err(|e| {
        failed(
            name,
            format!("宿主返回的 JSON 无法解析（{e}）；原始内容前 200 字：{}", head(&raw)),
        )
    })
}

fn head(s: &str) -> String {
    s.chars().take(200).collect()
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub document: Option<Document>,
    pub format: Option<u32>,
}

pub fn load() -> Result<Snapshot, PluginError> {
    let reply = cmd("storage.get", json!({}))?;
    let format = reply
        .get("format")
        .and_then(|v| v.as_u64())
        .map(|v| v as u32);
    let document = match reply.get("document") {
        None | Some(Value::Null) => None,
        Some(raw) => {
            let doc: Document = serde_json::from_value(raw.clone()).map_err(|e| {
                invalid(
                    "storage",
                    format!(
                        "已存数据不是合法的 Schema v2（{e}）；请用旧版导出迁移包后重新导入"
                    ),
                )
            })?;
            Some(doc)
        }
    };
    Ok(Snapshot { document, format })
}

/// 读取当前设计的数据；没有则以空文档开始（不写盘）。
/// `if_revision` 给了就必须与已存 `data_revision` 完全一致。
pub fn open(if_revision: Option<u64>) -> Result<Document, PluginError> {
    let snap = load()?;
    if let Some(fmt) = snap.format {
        if fmt > DATA_FORMAT {
            return Err(invalid(
                "storage",
                format!("该设计由更高版本写入（data_format {fmt}），当前插件只能只读打开"),
            ));
        }
    }
    let doc = snap.document.unwrap_or_default();
    if let Some(expected) = if_revision {
        if expected != doc.data_revision {
            return Err(invalid(
                "if_revision",
                format!(
                    "设计已被其他操作修改（期望 revision {expected}，当前 {}）。请刷新面板后重试",
                    doc.data_revision
                ),
            ));
        }
    }
    Ok(doc)
}

/// 整篇写回并递增 revision；返回新 revision。
pub fn save(doc: &mut Document) -> Result<u64, PluginError> {
    doc.schema_version = crate::schema::SCHEMA_VERSION;
    doc.data_revision = doc.data_revision.saturating_add(1);
    cmd("storage.set", json!({ "document": doc }))?;
    Ok(doc.data_revision)
}
