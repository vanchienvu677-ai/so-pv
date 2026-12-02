//! so-pv（湖阳 PV 压力容器）—— SolidCraft Wasm 插件入口（v0.9.0）。
//!
//! 已打通的全套压力容器参数化建模链路：
//! - `storage@0.1` Schema v2 的读写、乐观锁校验与失败回滚；
//! - 主构件：`insert-shell`、`insert-head`（DN200~5000）、`insert-cone`（GB/T 25198 锥段/锥封头）；
//! - 管口与人孔：`insert-nozzle`（DN15~800、封头接管、HG/T 20592 & HG/T 20615 焊颈/RF突面/螺栓孔/盲板/四向筋板、可选真实布尔开孔）、
//!   `insert-manhole`（HG/T 21518~21524 / NB/T 47021 专用人孔表/螺栓孔/铰链臂/可选真实开孔）；
//! - 补强与加强：`insert-repad`（NB/T 11025-2022 标准 D2 查表）、`insert-stiffener`（扁钢/T型钢外压加强圈）；
//! - 支座：`insert-support`（NB/T 47065.1 鞍座查表）、`insert-vertical-support`（NB/T 47065.3 耳座双筋板/螺栓孔、裙座地脚螺栓座/SM/SV、NB/T 47065.2 支腿）；
//! - 工艺件与附件：`insert-coil`（内/外加热盘管）、`insert-internal`（丝网除沫器 HG/T 21618、防冲板、防涡板、填料格栅、保温支撑圈）、`insert-accessory`（HG/T 21574 SP/TPB 吊耳、铭牌支架、接地板）。

wit_bindgen::generate!({
    path: "wit/craft-plugin.wit",
    world: "panel-plugin",
});

mod accessory;
mod adopt;
mod catalog;
mod coil;
mod cone;
mod error;
mod geometry;
mod internal;
mod manhole;
mod panel;
mod repad;
mod saddle;
mod schema;
mod stiffener;
mod store;
mod topology;
mod vertical_support;
mod vessel_flange;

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
        store::begin_run();
        let p = parse_params(&params)?;
        // 朝向闸门：立式装配的建模几何通道尚未开放（构件按 X 轴建模）。
        // 立式设计的正确路径：pv-adopt 收编（零写入）+ pv-sync 重排（沿 Z）。
        if entry.starts_with("insert-") {
            let snap = store::load()?;
            if let Some(doc) = snap.document {
                if doc
                    .assembly()
                    .map(|a| a.orientation.eq_ignore_ascii_case("vertical"))
                    .unwrap_or(false)
                {
                    return Err(error::invalid(
                        "assembly",
                        "立式装配的建模通道尚未开放（几何入口仅支持卧式）；立式设计请用 pv-adopt 收编后用 pv-sync 重排",
                    ));
                }
            }
        }
        let reply = match entry.as_str() {
            "pv-init" => init(&p)?,
            "pv-selfcheck" => selfcheck()?,
            "pv-refresh" => {
                // 监听器与手动点击共用这个入口：监听器只有 1,000,000 fuel，
                // 不能读整份文档重建树，只写一行提示；点工具栏「刷新」才做全量重建。
                if p.get("design").is_some() {
                    panel::refresh_hint()?;
                } else {
                    panel::refresh()?;
                }
                json!({ "ok": true })
            }
            "pv-inspect" => {
                let row = p
                    .get("row")
                    .or_else(|| p.get("id"))
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                let found = panel::inspect(row)?;
                json!({ "ok": true, "found": found })
            }
            "pv-ws-enter" => {
                panel::refresh()?;
                json!({ "ok": true })
            }
            "pv-ws-exit" => json!({ "ok": true }),
            "pv-adopt" => adopt::scan()?,
            "pv-adopt-confirm" => adopt::confirm(&p)?,
            "insert-shell" => geometry::with_rollback(|| geometry::insert_shell(&p))?,
            "insert-head" => geometry::with_rollback(|| geometry::insert_head(&p))?,
            "insert-cone" => geometry::with_rollback(|| cone::insert(&p))?,
            "insert-spherical-head" => {
                geometry::with_rollback(|| geometry::insert_spherical_head(&p))?
            }
            "insert-flat-head" => geometry::with_rollback(|| geometry::insert_flat_head(&p))?,
            "insert-dished-head" => geometry::with_rollback(|| geometry::insert_dished_head(&p))?,
            "insert-vessel-flange" => geometry::with_rollback(|| vessel_flange::insert(&p))?,
            "insert-nozzle" => geometry::with_rollback(|| geometry::insert_nozzle(&p))?,
            "insert-manhole" => geometry::with_rollback(|| manhole::insert(&p))?,
            "insert-repad" => geometry::with_rollback(|| repad::insert(&p))?,
            "insert-stiffener" => geometry::with_rollback(|| stiffener::insert(&p))?,
            "insert-support" => geometry::with_rollback(|| saddle::insert(&p))?,
            "insert-vertical-support" => {
                geometry::with_rollback(|| vertical_support::insert(&p))?
            }
            "insert-coil" => geometry::with_rollback(|| coil::insert(&p))?,
            "insert-internal" => geometry::with_rollback(|| internal::insert(&p))?,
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
                | "insert-spherical-head"
                | "insert-flat-head"
                    | "insert-dished-head"
                    | "insert-vessel-flange"
                    | "insert-nozzle"
                    | "insert-manhole"
                    | "insert-repad"
                    | "insert-stiffener"
                    | "insert-support"
                    | "insert-vertical-support"
                    | "insert-coil"
                    | "insert-internal"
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
