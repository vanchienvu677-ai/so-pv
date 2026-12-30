//! 存储层：`storage@0.1` 主文档的读取、写入与修订号校验。
//!
//! 约定：
//! - 读：`storage.get` 返回 `{document, format, ...}`；`document` 为空表示该设计还没有本插件数据。
//! - 写：`storage.set` 整篇替换，一次 undone 编辑；写入前必须校验 `if_revision`。
//! - 只读保护：`format` 高于当前实现时拒绝写入，交给宿主提示升级插件。

use crate::core::context::{self, BatchState};
use crate::craft::plugin::commands;
use crate::craft::plugin::types::PluginError;
use crate::error::{failed, invalid};
use crate::schema::{Document, DATA_FORMAT, SCHEMA_VERSION};
use serde::Deserialize;
use serde_json::{json, Value};

/// 宿主单次快速 `execute` 的 host_calls 上限（与 plugin.json 的 runtime.limits.host_calls 一致）。
pub const HOST_CALL_LIMIT: u32 = 256;
/// 宿主 `job: true` 长任务入口的保守可用 host_calls 上限（SolidCraft 保证至少 1,048,576）。
pub const JOB_HOST_CALL_LIMIT: u32 = 1_000_000;
/// 预留给入口收尾（面板刷新、批量落盘）的调用数。
pub const HOST_CALL_RESERVE: u32 = 32;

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

/// 宿主 `storage.get` 的返回结构：直接反序列化成类型化 `Document`，不经过 `Value` 树中转。
#[derive(Deserialize)]
struct StorageReply {
    #[serde(default)]
    document: Option<Document>,
    #[serde(default)]
    format: Option<u32>,
}

fn parse_storage_error(e: serde_json::Error) -> PluginError {
    invalid(
        "storage",
        format!("已存数据不是合法的 Schema v2（{e}）；请用旧版导出迁移包后重新导入"),
    )
}

/// 宿主原始命令通道：大文档读写直接传/收 JSON 文本，避免 `Value` 中转与双重序列化。
fn run_raw(name: &str, args: &str) -> Result<String, PluginError> {
    #[cfg(test)]
    if let Some(result) = TEST_COMMAND.with(|command| {
        command.borrow_mut().as_mut().map(|mock| {
            let args = serde_json::from_str::<Value>(args).unwrap_or(Value::Null);
            mock(name, args)
        })
    }) {
        return result.map(|value| value.to_string());
    }
    note_host_call();
    commands::run(name, args)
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
    let raw = run_raw(name, &args.to_string())?;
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
    context::with_mut(|ctx| ctx.host_calls += 1);
}

/// 本次入口已用的宿主调用数；批量入口据此做预算预检。
pub fn host_calls_used() -> u32 {
    context::with(|ctx| ctx.host_calls)
}

/// 标记当前入口是否为 `job: true` 长任务（放宽 host_calls 预算至百万级）。
pub fn set_job_budget(is_job: bool) {
    context::with_mut(|ctx| ctx.job_budget = is_job);
}

/// 当前入口是否为 `job: true` 长任务。
pub fn is_job_budget() -> bool {
    context::with(|ctx| ctx.job_budget)
}

/// 当前入口的有效 host_calls 上限（普通入口 256，长任务 1,000,000）。
pub fn effective_host_call_limit() -> u32 {
    if is_job_budget() {
        JOB_HOST_CALL_LIMIT
    } else {
        HOST_CALL_LIMIT
    }
}

/// 开启批量事务：预读并反序列化一次文档，后续 `store::open/save` 都作用于内存里的类型化副本，
/// 批内不再发生 JSON 往返。
pub fn begin_batch() -> Result<(), PluginError> {
    if context::with(|ctx| ctx.batch.is_some()) {
        return Err(failed("batch", "同一次调用内不允许嵌套批量事务"));
    }
    let raw = run_raw("storage.get", "{}")?;
    let reply: StorageReply = serde_json::from_str(&raw).map_err(parse_storage_error)?;
    let start_revision = reply
        .document
        .as_ref()
        .map(|doc| doc.data_revision)
        .unwrap_or(0);
    context::with_mut(|ctx| {
        ctx.batch = Some(BatchState {
            document: reply.document,
            format: reply.format,
            start_revision,
            dirty: false,
        });
    });
    Ok(())
}

/// 提交批量事务：修订号没被并发改动时，整批只写一次盘。
pub fn commit_batch() -> Result<u64, PluginError> {
    let batch = context::with_mut(|ctx| ctx.batch.take());
    let Some(batch) = batch else {
        return Ok(0);
    };
    if !batch.dirty {
        return Ok(batch.start_revision);
    }
    // 只读取宿主当前修订号，不重建整篇 Value 树；比对逻辑与旧实现一致。
    let fresh_raw = run_raw("storage.get", "{}")?;
    let current: RevisionReply = serde_json::from_str(&fresh_raw)
        .map_err(|e| invalid("storage", format!("读取当前修订号失败（{e}）")))?;
    let current = current
        .document
        .map(|doc| doc.data_revision)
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
    let (revision, payload) = {
        let Some(doc) = batch.document.as_ref() else {
            return Ok(batch.start_revision);
        };
        (doc.data_revision, storage_set_payload(doc)?)
    };
    run_raw("storage.set", &payload)?;
    // 提交成功后把文档副本留在本次入口上下文，提交后的面板刷新无需再向宿主读一遍。
    context::with_mut(|ctx| ctx.committed = batch.document);
    Ok(revision)
}

#[derive(Deserialize)]
struct RevisionReply {
    #[serde(default)]
    document: Option<RevisionDocument>,
}

#[derive(Deserialize)]
struct RevisionDocument {
    #[serde(default)]
    data_revision: u64,
}

fn storage_set_payload(doc: &Document) -> Result<String, PluginError> {
    let body = serde_json::to_string(doc)
        .map_err(|e| failed("storage.set", format!("文档序列化失败（{e}）")))?;
    let mut payload = String::with_capacity(body.len() + 16);
    payload.push_str("{\"document\":");
    payload.push_str(&body);
    payload.push('}');
    Ok(payload)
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

/// 读取当前文档；批量事务内直接克隆内存里的类型化副本，本入口刚提交过则复用提交副本，
/// 不触发宿主调用与 JSON 解析。
pub fn load() -> Result<Snapshot, PluginError> {
    let cached = context::with(|ctx| {
        if let Some(batch) = ctx.batch.as_ref() {
            return Some(Snapshot {
                document: batch.document.clone(),
                format: batch.format,
            });
        }
        ctx.committed.as_ref().map(|doc| Snapshot {
            document: Some(doc.clone()),
            format: Some(DATA_FORMAT),
        })
    });
    if let Some(snapshot) = cached {
        return Ok(snapshot);
    }
    let raw = run_raw("storage.get", "{}")?;
    let reply: StorageReply = serde_json::from_str(&raw).map_err(parse_storage_error)?;
    Ok(Snapshot {
        document: reply.document,
        format: reply.format,
    })
}

/// 读取当前文档的只读视图：批量事务内零克隆借用内存副本；事务外回退到 [`load`]。
/// 闭包只允许做纯读取/拷贝，不可在闭包内调用会读写上下文的 store 函数。
pub fn with_document<R>(f: impl FnOnce(Option<&Document>) -> R) -> Result<R, PluginError> {
    let mut f = Some(f);
    let result = context::with(|ctx| {
        let batch = ctx.batch.as_ref()?;
        let f = f.take()?;
        Some(f(batch.document.as_ref()))
    });
    if let Some(result) = result {
        return Ok(result);
    }
    let snap = load()?;
    match f.take() {
        Some(f) => Ok(f(snap.document.as_ref())),
        None => Err(failed("store", "with_document 闭包已被消费")),
    }
}

/// 事务内子操作回滚快照：批量事务里保存类型化文档副本；事务外保留原始 JSON（含旧版字段）。
pub(crate) enum DocSnapshot {
    Batch(Box<Option<Document>>),
    Raw(Value),
}

/// 拍一份当前文档快照，供 `core::cad_ops::try_with_rollback` 在子操作失败时恢复。
pub(crate) fn snapshot() -> Result<DocSnapshot, PluginError> {
    let cached = context::with(|ctx| ctx.batch.as_ref().map(|batch| batch.document.clone()));
    if let Some(document) = cached {
        return Ok(DocSnapshot::Batch(Box::new(document)));
    }
    let mut reply = cmd("storage.get", json!({}))?;
    let document = reply
        .as_object_mut()
        .and_then(|object| object.remove("document"))
        .ok_or_else(|| failed("storage.get", "返回值缺少 document"))?;
    Ok(DocSnapshot::Raw(document))
}

/// 子操作失败后恢复快照。批量事务内只改内存副本，不再额外调用宿主 `storage.set`。
pub(crate) fn restore_snapshot(before: DocSnapshot) -> Result<(), PluginError> {
    match before {
        DocSnapshot::Batch(document) => {
            let document = *document;
            context::with_mut(|ctx| {
                if let Some(batch) = ctx.batch.as_mut() {
                    if batch.document != document {
                        batch.document = document;
                        batch.dirty = true;
                    }
                }
            });
            Ok(())
        }
        DocSnapshot::Raw(document) => {
            cmd("storage.set", json!({ "document": document }))?;
            Ok(())
        }
    }
}

/// 读取当前设计的数据；没有则以空文档开始（不写盘）。
/// 传入 `if_revision` 时必须与已存 `data_revision` 一致；留空（如桌面端一键触发）则按当前修订打开。
pub fn open(if_revision: Option<u64>) -> Result<Document, PluginError> {
    Ok(open_with_existence(if_revision)?.0)
}

/// 同 [`open`]，额外返回此前是否已有已存文档（供 `pv-init` 一次读取同时判断 created）。
pub fn open_with_existence(if_revision: Option<u64>) -> Result<(Document, bool), PluginError> {
    let snap = load()?;
    if let Some(fmt) = snap.format {
        if fmt > DATA_FORMAT {
            return Err(invalid(
                "storage",
                format!("该设计由更高版本写入（data_format {fmt}），当前插件只能只读打开"),
            ));
        }
    }
    let existed = snap.document.is_some();
    let doc = snap.document.unwrap_or_default();
    if let Some(expected) = if_revision {
        ensure_revision(expected, doc.data_revision)?;
    }
    Ok((doc, existed))
}

/// 写入前再次读取 revision，尽量缩短建模期间发生并发修改的竞争窗口。
/// storage.set 当前没有 compare-and-swap 参数，因此最终的比对与写入无法原子化。
pub fn save(doc: &mut Document) -> Result<u64, PluginError> {
    if context::with(|ctx| ctx.batch.is_some()) {
        let current = context::with(|ctx| {
            ctx.batch
                .as_ref()
                .and_then(|batch| batch.document.as_ref())
                .map(|d| d.data_revision)
                .unwrap_or(0)
        });
        ensure_revision(doc.data_revision, current).map_err(|_| {
            invalid(
                "if_revision",
                format!(
                    "保存前发现数据已变化（期望 revision {}，当前 {current}）。本次几何将回滚，请刷新后重试",
                    doc.data_revision
                ),
            )
        })?;
        doc.schema_version = SCHEMA_VERSION;
        doc.data_revision = doc
            .data_revision
            .checked_add(1)
            .ok_or_else(|| invalid("data_revision", "数据修订号已达上限，无法继续写入"))?;
        let revision = doc.data_revision;
        let copy = doc.clone();
        context::with_mut(|ctx| {
            if let Some(batch) = ctx.batch.as_mut() {
                batch.document = Some(copy);
                batch.dirty = true;
            }
        });
        return Ok(revision);
    }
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
    doc.schema_version = SCHEMA_VERSION;
    doc.data_revision = doc
        .data_revision
        .checked_add(1)
        .ok_or_else(|| invalid("data_revision", "数据修订号已达上限，无法继续写入"))?;
    let payload = storage_set_payload(doc)?;
    run_raw("storage.set", &payload)?;
    let revision = doc.data_revision;
    let copy = doc.clone();
    context::with_mut(|ctx| ctx.committed = Some(copy));
    Ok(revision)
}

/// 每个入口开始时调用：宿主可能复用实例，统一清空所有单次运行态上下文。
pub fn begin_run() {
    context::reset();
}

/// 查询当前是否运行在宿主「实时预览」沙盒中（300ms 防抖试跑，结果将被丢弃）。
/// 同一次运行内只问宿主一次，结果在 `begin_run` 前保持不变。
pub fn is_preview() -> bool {
    if let Some(flag) = context::with(|ctx| ctx.preview) {
        return flag;
    }
    let flag = cmd("plugin.preview", json!({}))
        .ok()
        .and_then(|v| v.get("preview").and_then(|b| b.as_bool()))
        .unwrap_or(false);
    context::with_mut(|ctx| ctx.preview = Some(flag));
    flag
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
    use super::{ensure_revision, effective_host_call_limit, set_job_budget, HOST_CALL_LIMIT, JOB_HOST_CALL_LIMIT};

    #[test]
    fn matching_revision_is_accepted() {
        assert!(ensure_revision(7, 7).is_ok());
    }

    #[test]
    fn stale_revision_is_rejected() {
        assert!(ensure_revision(7, 8).is_err());
    }

    #[test]
    fn job_budget_raises_effective_host_call_limit() {
        crate::core::context::reset();
        assert_eq!(effective_host_call_limit(), HOST_CALL_LIMIT);
        set_job_budget(true);
        assert_eq!(effective_host_call_limit(), JOB_HOST_CALL_LIMIT);
        crate::core::context::reset();
    }
}