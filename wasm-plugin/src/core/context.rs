//! 单次插件调用（`execute`）统一运行时上下文。
//!
//! 将原本分散在 `store.rs`、`core/cad_ops.rs` 与 `reconcile.rs` 的线程局部状态
//! 收敛到单一 `RunContext`，确保每次 `begin_run()` 都能无遗漏地重置全量运行态。
//! 注意：所有访问函数均只做短借用，绝不跨用户闭包持有 `RefMut`。

use crate::schema::Document;
use serde_json::Value;
use std::cell::RefCell;

/// 批量事务内存状态（对应 `store::begin_batch` / `commit_batch`）。
/// 直接缓存类型化 `Document`，避免批内每次 `storage.get` 都克隆整份 JSON 再反序列化。
pub(crate) struct BatchState {
    pub document: Option<Document>,
    pub format: Option<u32>,
    pub start_revision: u64,
    pub dirty: bool,
}

/// 级联子操作回滚追踪资源（对应 `core::cad_ops::try_with_rollback`）。
#[derive(Default)]
pub(crate) struct RollbackResources {
    pub components: Vec<u64>,
    pub parameters: Vec<String>,
}

/// 原位编辑构建上下文（对应 `reconcile::execute_insert`）。
#[derive(Default)]
pub(crate) struct EditBuild {
    pub main_index: Option<usize>,
    pub opening: Option<(String, Option<String>, Value)>,
}

#[derive(Default)]
pub(crate) struct RunContext {
    pub preview: Option<bool>,
    pub host_calls: u32,
    /// 当前入口是否声明了 `job: true`（宿主放宽至 1,048,576 次 host_calls 与 10 分钟时限）。
    pub job_budget: bool,
    /// 向导批量建模阶段暂缓单件立式旋转，由向导末尾统一绕 Y 轴转至 `+Z`；
    /// 此期间父壳体仍在卧式 `+X` 坐标系，因此开孔圆柱不可提前转到立式。
    pub defer_vertical_transform: bool,
    pub batch: Option<BatchState>,
    /// 本入口刚提交成功的文档副本：同一入口内后续读（如提交后面板刷新）不再向宿主重读重解析。
    pub committed: Option<Document>,
    pub rollback: Option<RollbackResources>,
    pub edit_build: Option<EditBuild>,
}

thread_local! {
    static RUN_CTX: RefCell<RunContext> = RefCell::new(RunContext::default());
}

/// 每次入口开始时统一重置所有运行态，防止宿主复用 Wasm 实例时状态跨调用污染。
pub(crate) fn reset() {
    RUN_CTX.with(|ctx| *ctx.borrow_mut() = RunContext::default());
}

pub(crate) fn with<R>(f: impl FnOnce(&RunContext) -> R) -> R {
    RUN_CTX.with(|ctx| f(&ctx.borrow()))
}

pub(crate) fn with_mut<R>(f: impl FnOnce(&mut RunContext) -> R) -> R {
    RUN_CTX.with(|ctx| f(&mut ctx.borrow_mut()))
}
