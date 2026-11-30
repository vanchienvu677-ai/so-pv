//! so-pv（湖阳 PV 压力容器）重写版骨架 —— SolidCraft Wasm 插件入口。
//!
//! 本增量只打通「架构 + 一条垂直切片」：
//! - `storage@0.1` Schema v2 的读写与 revision 校验；
//! - 「装配点 → 主构件串联」拓扑（纯函数 + 单元测试）；
//! - `insert-shell` 真实建模（参数表达式绑定、+X 主轴、失败回滚）；
//! - `pv-sync` 刚体平移重排（位移 = 目标 − 已记，幂等）；
//! - 停靠面板三层树 + 工作空间 + 表单回改入口。
//! 管口/支座/导出等入口先以 `unsupported` 占位，不假装成功。

wit_bindgen::generate!({
    path: "wit/craft-plugin.wit",
    world: "panel-dialog-plugin",
});

mod catalog;
mod error;
mod geometry;
mod panel;
mod repad;
mod saddle;
mod schema;
mod store;
mod topology;

use craft::plugin::log::{self, Level};
use craft::plugin::types::PluginError;
use exports::craft::plugin::dialog_provider;
use exports::craft::plugin::entry::Guest;
use exports::craft::plugin::ui_provider;
use serde_json::{json, Value};

struct SoPv;

fn parse_params(raw: &str) -> Result<Value, PluginError> {
    if raw.trim().is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_str(raw).map_err(|e| error::invalid("params", format!("JSON 解析失败：{e}")))
}

fn selfcheck() -> Result<Value, PluginError> {
    let inspect = store::cmd(
        "document.inspect",
        json!({ "bodies": false, "timeline": false, "sketch_counts": false }),
    )
    .unwrap_or(Value::Null);
    let components = store::cmd("component.list", json!({ "compact": true, "bodies": false }))
        .unwrap_or(Value::Null);
    let snap = store::load()?;

    let count = components
        .get("components")
        .and_then(|v| v.as_array())
        .map(|a| a.len())
        .unwrap_or(0);

    Ok(json!({
        "ok": true,
        "design_name": inspect.get("name").cloned().unwrap_or(Value::Null),
        "units": inspect.get("units").cloned().unwrap_or(Value::Null),
        "component_count": count,
        "has_data": snap.document.is_some(),
        "schema_version": snap.document.as_ref().map(|d| d.schema_version).unwrap_or(0),
        "data_revision": snap.document.as_ref().map(|d| d.data_revision).unwrap_or(0),
        "data_format": snap.format,
        "layout": "external:layouts/vessel_panel.json",
    }))
}

fn init() -> Result<Value, PluginError> {
    let existing = store::load()?.document;
    let created = existing.is_none();
    let mut doc = existing.unwrap_or_default();
    doc.schema_version = schema::SCHEMA_VERSION;
    let revision = store::save(&mut doc)?;
    panel::refresh()?;
    Ok(json!({
        "ok": true,
        "created": created,
        "schema_version": schema::SCHEMA_VERSION,
        "data_revision": revision,
    }))
}

impl Guest for SoPv {
    fn execute(entry: String, params: String) -> Result<String, PluginError> {
        log::log(Level::Debug, &format!("so-pv entry={entry}"));
        let p = parse_params(&params)?;
        let reply = match entry.as_str() {
            "pv-init" => init()?,
            "pv-selfcheck" => selfcheck()?,
            "pv-refresh" => {
                panel::refresh()?;
                json!({ "ok": true })
            }
            "pv-edit" => {
                let row = p
                    .get("row")
                    .or_else(|| p.get("id"))
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                panel::open_row_form(row)?;
                json!({ "ok": true, "opened": row })
            }
            "pv-ws-enter" => {
                panel::refresh()?;
                json!({ "ok": true })
            }
            "pv-ws-exit" => json!({ "ok": true }),
            "insert-shell" => geometry::with_rollback(|| geometry::insert_shell(&p))?,
            "insert-head" => geometry::with_rollback(|| geometry::insert_head(&p))?,
            "insert-nozzle" => geometry::with_rollback(|| geometry::insert_nozzle(&p))?,
            "insert-repad" => geometry::with_rollback(|| repad::insert(&p))?,
            "insert-support" => geometry::with_rollback(|| saddle::insert(&p))?,
            "pv-sync" => geometry::sync_layout()?,
            other => {
                return Err(error::invalid("entry", format!("未知入口 {other}")));
            }
        };
        // 建模/存储类入口成功后主动刷新面板。
        // 实测 0.52.0：仅靠 design.changed 监听，插入完成后结构树会停留在旧快照。
        if matches!(
            entry.as_str(),
            "pv-init"
                | "insert-shell"
                | "insert-head"
                | "insert-nozzle"
                | "insert-repad"
                | "insert-support"
                | "pv-sync"
        ) {
            if let Err(e) = panel::refresh() {
                log::log(Level::Warn, &format!("面板刷新失败：{e:?}"));
            }
        }
        Ok(reply.to_string())
    }
}

impl ui_provider::Guest for SoPv {
    fn describe() -> craft::plugin::ui::Declarations {
        panel::declarations()
    }

    fn on_event(_event: craft::plugin::ui::UiEvent) -> Result<(), PluginError> {
        Ok(())
    }

    fn on_enter(_workspace: String) -> Result<(), PluginError> {
        panel::refresh()
    }

    fn on_exit(_workspace: String) -> Result<(), PluginError> {
        Ok(())
    }
}

impl dialog_provider::Guest for SoPv {
    fn update_fields(_entry: String, _values: String) -> Result<String, PluginError> {
        // 骨架阶段不做动态字段修补；保持空补丁，避免拖慢打开表单。
        Ok("{}".to_string())
    }
}

export!(SoPv);
