//! 存储层：`storage@0.1` 主文档的读取、写入与修订号校验。
//!
//! 约定：
//! - 读：`storage.get` 返回 `{document, format, ...}`；`document` 为空表示该设计还没有本插件数据。
//! - 写：`storage.set` 整篇替换，一次 undone 编辑；写入前必须校验 `if_revision`。
//! - 只读保护：`format` 高于当前实现时拒绝写入，交给宿主提示升级插件。

use crate::craft::plugin::commands;
use crate::craft::plugin::types::PluginError;
use crate::error::{failed, invalid};
use crate::schema::{Document, DATA_FORMAT};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};

thread_local! {
    /// 一次 `execute` 内的预览标记缓存：`plugin.preview` 是一次宿主往返，建模入口以前会问 2~3 次。
    static PREVIEW: Cell<Option<bool>> = const { Cell::new(None) };
    /// 本次 `execute` 已用的宿主调用数，用于调用预算预检（宿主 256 次硬停）。
    static HOST_CALLS: Cell<u32> = const { Cell::new(0) };
    /// 批量事务：循环内 `storage.get/set` 全部走内存，结束时一次落盘。
    static BATCH: RefCell<Option<Batch>> = const { RefCell::new(None) };
}

/// 宿主单次 `execute` 的 host_calls 上限（与 plugin.json 的 runtime.limits.host_calls 一致）。
pub const HOST_CALL_LIMIT: u32 = 256;
/// 预留给入口收尾（面板刷新、批量落盘）的调用数。
pub const HOST_CALL_RESERVE: u32 = 32;

struct Batch {
    document: Value,
    format: Option<u32>,
    /// 批次开始时的 data_revision：落盘前比对，防止覆盖并发修改。
    start_revision: u64,
    dirty: bool,
}

#[cfg(test)]
type TestCommand = Box<dyn FnMut(&str, Value) -> Result<Value, PluginError>>;

#[cfg(test)]
thread_local! {
    static TEST_COMMAND: std::cell::RefCell<Option<TestCommand>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
pub(crate) fn with_test_commands<T>(
    mock: impl FnMut(&str, Value) -> Result<Value, PluginError> + 'static,
    run: impl FnOnce() -> T,
) -> T {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            TEST_COMMAND.with(|command| *command.borrow_mut() = None);
        }
    }
    TEST_COMMAND.with(|command| *command.borrow_mut() = Some(Box::new(mock)));
    let _reset = Reset;
    run()
}

pub fn cmd(name: &str, args: Value) -> Result<Value, PluginError> {
    #[cfg(test)]
    if let Some(result) = TEST_COMMAND.with(|command| {
        command
            .borrow_mut()
            .as_mut()
            .map(|mock| mock(name, args.clone()))
    }) {
        return result;
    }
    if let Some(reply) = batch_reply(name, &args) {
        return Ok(reply);
    }
    note_host_call();
    let raw = commands::run(name, &args.to_string())?;
    if raw.trim().is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(&raw).map_err(|e| {
        failed(
            name,
            format!(
                "宿主返回的 JSON 无法解析（{e}）；原始内容前 200 字：{}",
                head(&raw)
            ),
        )
    })
}

fn note_host_call() {
    HOST_CALLS.with(|c| c.set(c.get() + 1));
}

/// 本次入口已用的宿主调用数；批量入口据此做预算预检。
pub fn host_calls_used() -> u32 {
    HOST_CALLS.with(|c| c.get())
}

/// 批量事务内的 `storage.*` 走内存；返回 `Some` 表示已拦截，没有发生宿主往返。
fn batch_reply(name: &str, args: &Value) -> Option<Value> {
    BATCH.with(|slot| {
        let mut slot = slot.borrow_mut();
        let batch = slot.as_mut()?;
        match name {
            "storage.get" => Some(json!({
                "document": batch.document,
                "format": batch.format,
            })),
            "storage.set" => {
                if let Some(doc) = args.get("document") {
                    batch.document = doc.clone();
                    batch.dirty = true;
                }
                Some(json!({}))
            }
            _ => None,
        }
    })
}

/// 开启批量事务：预读一次文档，后续 `store::open/save/raw_document` 都作用于内存副本。
pub fn begin_batch() -> Result<(), PluginError> {
    if BATCH.with(|slot| slot.borrow().is_some()) {
        return Err(failed("batch", "同一次调用内不允许嵌套批量事务"));
    }
    let reply = cmd("storage.get", json!({}))?;
    let document = reply.get("document").cloned().unwrap_or(Value::Null);
    let format = reply
        .get("format")
        .and_then(|v| v.as_u64())
        .map(|v| v as u32);
    let start_revision = document
        .get("data_revision")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    BATCH.with(|slot| {
        *slot.borrow_mut() = Some(Batch {
            document,
            format,
            start_revision,
            dirty: false,
        })
    });
    Ok(())
}

/// 提交批量事务：修订号没被并发改动时，整批只写一次盘。
pub fn commit_batch() -> Result<u64, PluginError> {
    let batch = BATCH.with(|slot| slot.borrow_mut().take());
    let batch = match batch {
        Some(batch) => batch,
        None => return Ok(0),
    };
    if !batch.dirty {
        return Ok(batch.start_revision);
    }
    let fresh = cmd("storage.get", json!({}))?;
    let current = fresh
        .get("document")
        .and_then(|doc| doc.get("data_revision"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    if current != batch.start_revision {
        return Err(invalid(
            "if_revision",
            format!(
                "批量写入前发现数据已变化（批次开始 revision {}，当前 {}）。本次批量未写入，请刷新后重试",
                batch.start_revision, current
            ),
        ));
    }
    cmd("storage.set", json!({ "document": batch.document }))?;
    let revision = batch
        .document
        .get("data_revision")
        .and_then(|v| v.as_u64())
        .unwrap_or(batch.start_revision);
    Ok(revision)
}

/// 放弃批量事务（错误路径用；正常的 `begin_run` 也会清空）。
pub fn abort_batch() {
    BATCH.with(|slot| {
        let _ = slot.borrow_mut().take();
    });
}

fn head(s: &str) -> String {
    s.chars().take(200).collect()
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub document: Option<Document>,
    pub format: Option<u32>,
}

fn ensure_revision(expected: u64, actual: u64) -> Result<(), PluginError> {
    if expected == actual {
        return Ok(());
    }
    Err(invalid(
        "if_revision",
        format!(
            "设计已被其他操作修改（期望 revision {expected}，当前 {actual}）。请刷新面板后重试"
        ),
    ))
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
                    format!("已存数据不是合法的 Schema v2（{e}）；请用旧版导出迁移包后重新导入"),
                )
            })?;
            Some(doc)
        }
    };
    Ok(Snapshot { document, format })
}

/// 保留子操作前的原始 JSON，包括旧版字段和未初始化的 null。
pub(crate) fn raw_document() -> Result<Value, PluginError> {
    let mut reply = cmd("storage.get", json!({}))?;
    reply
        .as_object_mut()
        .and_then(|object| object.remove("document"))
        .ok_or_else(|| failed("storage.get", "返回值缺少 document"))
}

/// 读取当前设计的数据；没有则以空文档开始（不写盘）。
/// 传入 `if_revision` 时必须与已存 `data_revision` 一致；留空（如桌面端一键触发）则按当前修订打开。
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
        ensure_revision(expected, doc.data_revision)?;
    }
    Ok(doc)
}

/// 写入前再次读取 revision，尽量缩短建模期间发生并发修改的竞争窗口。
/// storage.set 当前没有 compare-and-swap 参数，因此最终的比对与写入无法原子化。
pub fn save(doc: &mut Document) -> Result<u64, PluginError> {
    let current = load()?.document.unwrap_or_default();
    ensure_revision(doc.data_revision, current.data_revision).map_err(|_| {
        invalid(
            "if_revision",
            format!(
                "保存前发现数据已变化（期望 revision {}，当前 {}）。本次几何将回滚，请刷新后重试",
                doc.data_revision, current.data_revision
            ),
        )
    })?;
    doc.schema_version = crate::schema::SCHEMA_VERSION;
    doc.data_revision = doc
        .data_revision
        .checked_add(1)
        .ok_or_else(|| invalid("data_revision", "数据修订号已达上限，无法继续写入"))?;
    cmd("storage.set", json!({ "document": doc }))?;
    Ok(doc.data_revision)
}

/// 每个入口开始时调用：宿主可能复用实例，上一次运行的预览标记不能带到下一次。
pub fn begin_run() {
    PREVIEW.with(|c| c.set(None));
    HOST_CALLS.with(|c| c.set(0));
    abort_batch();
}

/// 查询当前是否运行在宿主「实时预览」沙盒中（300ms 防抖试跑，结果将被丢弃）。
/// 同一次运行内只问宿主一次，结果在 `begin_run` 前保持不变。
pub fn is_preview() -> bool {
    PREVIEW.with(|c| match c.get() {
        Some(flag) => flag,
        None => {
            let flag = cmd("plugin.preview", json!({}))
                .ok()
                .and_then(|v| v.get("preview").and_then(|b| b.as_bool()))
                .unwrap_or(false);
            c.set(Some(flag));
            flag
        }
    })
}

/// 正式运行提交存储；实时预览模式下跳过写盘，直接返回当前修订号。
pub fn commit_or_preview(doc: &mut Document) -> Result<(u64, bool), PluginError> {
    if is_preview() {
        return Ok((doc.data_revision, true));
    }
    Ok((save(doc)?, false))
}

/// 读取 `user-storage@0.1` 跨设计用户偏好（字符串）。无记录、宿主未授权或单测环境下静默返回 `None`。
#[cfg(target_arch = "wasm32")]
pub fn pref_get_str(key: &str) -> Option<String> {
    note_host_call();
    let raw = crate::craft::plugin::user_storage::get(key).ok()??;
    serde_json::from_str::<String>(&raw)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn pref_get_str(_key: &str) -> Option<String> {
    None
}

/// 写入 `user-storage@0.1` 跨设计用户偏好（仅在非预览的 `edit` 入口调用，不产生撤销步）。
#[cfg(target_arch = "wasm32")]
pub fn pref_set_str(key: &str, val: &str) {
    let trimmed = val.trim();
    if trimmed.is_empty() || is_preview() {
        return;
    }
    note_host_call();
    let _ = crate::craft::plugin::user_storage::set(key, &json!(trimmed).to_string());
}

#[cfg(not(target_arch = "wasm32"))]
pub fn pref_set_str(_key: &str, _val: &str) {}

/// 调用 `forms@0.1` 打开预填参数的宿主原生表单。
/// 在无界面/CLI 模式下宿主返回 `PluginError::Unsupported`，本函数静默返回 `Ok(false)` 而不报错。
#[cfg(target_arch = "wasm32")]
pub fn open_form(entry: &str, params: &Value) -> Result<bool, PluginError> {
    note_host_call();
    match crate::craft::plugin::forms::open(entry, &params.to_string()) {
        Ok(()) => Ok(true),
        Err(PluginError::Unsupported(_)) => Ok(false),
        Err(e) => Err(e),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn open_form(_entry: &str, _params: &Value) -> Result<bool, PluginError> {
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::ensure_revision;

    #[test]
    fn matching_revision_is_accepted() {
        assert!(ensure_revision(7, 7).is_ok());
    }

    #[test]
    fn stale_revision_is_rejected() {
        assert!(ensure_revision(7, 8).is_err());
    }
}
