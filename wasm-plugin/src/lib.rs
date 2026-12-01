//! so-pv（湖阳 PV 压力容器）—— SolidCraft Wasm 插件入口。
//!
//! 已打通的核心链路：
//! - `storage@0.1` Schema v2 的读写、乐观锁校验与失败回滚；
//! - 「装配点 → 主构件串联」拓扑（纯函数 + 单元测试）；
//! - 主构件：`insert-shell`、`insert-head`（DN200~5000）、`insert-cone`（GB/T 25198 锥段/锥封头）；
//! - 附属件：`insert-nozzle`（DN15~800、封头接管、欧标/美标法兰/盲板/小管口筋板）、
//!   `insert-manhole`（HG/T 21518~21524 / NB/T 47021 标准人孔）、`insert-repad`（NB/T 11025 补强圈）、
//!   `insert-stiffener`（外压扁钢/T型钢加强圈）、`insert-support`（NB/T 47065.1 鞍座）、
//!   `insert-vertical-support`（耳座/裙座/支腿）、`insert-accessory`（吊耳/铭牌/接地板）；
//! - `pv-sync` 刚体平移重排与停靠面板三层树。

wit_bindgen::generate!({
    path: "wit/craft-plugin.wit",
    world: "panel-plugin",
});

mod accessory;
mod catalog;
mod cone;
mod error;
mod geometry;
mod manhole;
mod panel;
mod repad;
mod saddle;
mod schema;
mod stiffener;
mod store;
mod topology;
mod vertical_support;

use craft::plugin::log::{self, Level};
use craft::plugin::types::PluginError;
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
    let components = store::cmd(
        "component.list",
        json!({ "compact": true, "bodies": false }),
    )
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

fn init(params: &Value) -> Result<Value, PluginError> {
    let if_revision = match params.get("if_revision") {
        None | Some(Value::Null) => None,
        Some(v) => Some(
            v.as_u64()
                .ok_or_else(|| error::invalid("if_revision", "数据修订号必须是非负整数"))?,
        ),
    };
    let existing = store::load()?.document;
    let created = existing.is_none();
    let mut doc = store::open(if_revision)?;
    doc.schema_version = schema::SCHEMA_VERSION;
    let revision = store::save(&mut doc)?;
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
        store::begin_run();
        let p = parse_params(&params)?;
        let reply = match entry.as_str() {
            "pv-init" => init(&p)?,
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
            "insert-cone" => geometry::with_rollback(|| cone::insert(&p))?,
            "insert-nozzle" => geometry::with_rollback(|| geometry::insert_nozzle(&p))?,
            "insert-manhole" => geometry::with_rollback(|| manhole::insert(&p))?,
            "insert-repad" => geometry::with_rollback(|| repad::insert(&p))?,
            "insert-stiffener" => geometry::with_rollback(|| stiffener::insert(&p))?,
            "insert-support" => geometry::with_rollback(|| saddle::insert(&p))?,
            "insert-vertical-support" => geometry::with_rollback(|| vertical_support::insert(&p))?,
            "insert-accessory" => geometry::with_rollback(|| accessory::insert(&p))?,
            "pv-sync" => geometry::with_rollback(|| geometry::sync_layout(&p))?,
            other => {
                return Err(error::invalid("entry", format!("未知入口 {other}")));
            }
        };
        if !store::is_preview()
            && matches!(
                entry.as_str(),
                "pv-init"
                    | "insert-shell"
                    | "insert-head"
                    | "insert-cone"
                    | "insert-nozzle"
                    | "insert-manhole"
                    | "insert-repad"
                    | "insert-stiffener"
                    | "insert-support"
                    | "insert-vertical-support"
                    | "insert-accessory"
                    | "pv-sync"
            )
        {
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
        Ok(())
    }

    fn on_exit(_workspace: String) -> Result<(), PluginError> {
        Ok(())
    }
}

export!(SoPv);
