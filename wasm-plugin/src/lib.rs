//! so-pv（湖阳 PV 压力容器）—— SolidCraft Wasm 插件入口（v0.9.4）。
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
    world: "panel-dialog-plugin",
});

mod adopt;
mod batch_nozzle;
mod builders;
mod catalog;
mod core;
mod dialogs;
mod error;
mod interference;
mod mass;
mod panel;
mod parent_resolve;
mod query;
mod reconcile;
mod reports;
mod schema;
mod standards;
mod store;
mod strength;
mod tech_spec;
mod topology;
mod wizard;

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

    let measured_metrics = snap.document.as_ref().and_then(panel::measure_summary);
    let mut out = serde_json::Map::new();
    out.insert("ok".into(), json!(true));
    out.insert(
        "design_name".into(),
        inspect.get("name").cloned().unwrap_or(Value::Null),
    );
    out.insert(
        "units".into(),
        inspect.get("units").cloned().unwrap_or(Value::Null),
    );
    out.insert("component_count".into(), json!(count));
    out.insert("has_data".into(), json!(snap.document.is_some()));
    out.insert(
        "schema_version".into(),
        json!(snap
            .document
            .as_ref()
            .map(|d| d.schema_version)
            .unwrap_or(0)),
    );
    out.insert(
        "data_revision".into(),
        json!(snap.document.as_ref().map(|d| d.data_revision).unwrap_or(0)),
    );
    out.insert("data_format".into(), json!(snap.format));
    out.insert("layout".into(), json!("external:layouts/vessel_panel.json"));
    if let Some(mm) = measured_metrics {
        out.insert("measured_metrics".into(), mm);
    }
    Ok(Value::Object(out))
}

fn init(params: &Value) -> Result<Value, PluginError> {
    let if_revision = match params.get("if_revision") {
        None | Some(Value::Null) => None,
        Some(v) => Some(
            v.as_u64()
                .ok_or_else(|| error::invalid("if_revision", "数据修订号必须是非负整数"))?,
        ),
    };
    let (mut doc, existed) = store::open_with_existence(if_revision)?;
    let created = !existed;
    doc.schema_version = schema::SCHEMA_VERSION;
    let mut rotated_components = 0usize;
    if let Some(orient) = params
        .get("orientation")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| s.eq_ignore_ascii_case("vertical") || s.eq_ignore_ascii_case("horizontal"))
    {
        let target = if orient.eq_ignore_ascii_case("vertical") {
            "vertical"
        } else {
            "horizontal"
        };
        let cur_orient = doc
            .assembly()
            .map(|a| a.orientation.as_str())
            .unwrap_or("horizontal");
        let has_geom = doc
            .assembly()
            .map(|a| !a.main_components.is_empty() || !a.attachments.is_empty())
            .unwrap_or(false);
        if !cur_orient.eq_ignore_ascii_case(target) && has_geom {
            let confirm_rotate = params
                .get("confirm_rotate")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if !confirm_rotate {
                return Err(error::invalid(
                    "orientation",
                    "当前设备已有 3D 构件，直接修改布置型式会导致几何与元数据撕裂；请勾选「同步旋转已有模型」(confirm_rotate=true) 执行安全方位切换",
                ));
            }
            rotated_components = reconcile::switch_orientation(&mut doc, target)?;
        } else {
            doc.assembly_mut().orientation = target.into();
        }
    }
    let orientation = doc
        .assembly()
        .map(|a| a.orientation.clone())
        .unwrap_or_else(|| "horizontal".into());
    let revision = store::save(&mut doc)?;
    Ok(json!({
        "ok": true,
        "created": created,
        "orientation": orientation,
        "rotated_components": rotated_components,
        "schema_version": schema::SCHEMA_VERSION,
        "data_revision": revision,
    }))
}

impl Guest for SoPv {
    fn execute(entry: String, params: String) -> Result<String, PluginError> {
        log::log(Level::Debug, &format!("so-pv entry={entry}"));
        store::begin_run();
        let is_job_entry = matches!(
            entry.as_str(),
            "pv-adopt"
                | "insert-agitator"
                | "pv-sync"
                | "pv-wizard-horizontal-tank"
                | "pv-batch-nozzle"
                | "insert-tube-bundle"
                | "insert-shell"
                | "insert-internal"
        );
        store::set_job_budget(is_job_entry);
        let p = parse_params(&params)?;
        // 常规修改入口整段包一次批量事务：命令内部多次 storage.get/set 合并为最后 1 次写盘，
        // 显著压缩宿主调用（塔器/换热器等满配场景 storage 占 40+ 次）。批量管口自带事务，不重复包。
        let batch_entry = !store::is_preview()
            && entry != "pv-batch-nozzle"
            && matches!(
                entry.as_str(),
                "pv-init"
                    | "pv-tech-spec"
                    | "pv-wizard-horizontal-tank"
                    | "pv-adopt"
                    | "pv-delete"
                    | "insert-shell"
                    | "insert-head"
                    | "insert-cone"
                    | "insert-vessel-flange"
                    | "insert-nozzle"
                    | "insert-manhole"
                    | "insert-repad"
                    | "insert-stiffener"
                    | "insert-support"
                    | "insert-coil"
                    | "insert-agitator"
                    | "insert-tube-bundle"
                    | "insert-internal"
                    | "insert-accessory"
                    | "pv-sync"
            );
        if batch_entry {
            store::begin_batch()?;
        }
        // 宿主仅提交成功的 edit 入口；失败或取消时丢弃整次几何与存储改动。
        let reply = match entry.as_str() {
            "pv-init" => init(&p)?,
            "pv-tech-spec" => tech_spec::update(&p)?,
            "pv-wizard-horizontal-tank" => wizard::horizontal_tank(&p)?,
            "pv-batch-nozzle" => batch_nozzle::run(&p)?,
            "pv-check" => match p
                .get("kind")
                .and_then(|v| v.as_str())
                .unwrap_or("selfcheck")
                .to_ascii_lowercase()
                .as_str()
            {
                "interference" => interference::run(&p)?,
                _ => selfcheck()?,
            },
            // 原 pv-export-bom / pv-export-nozzle-table 合并（受 32 个入口上限约束），新增 2D 工程图三表合一输出。
            "pv-export" => match p.get("kind").and_then(|v| v.as_str()).unwrap_or("bom") {
                k if k.eq_ignore_ascii_case("nozzle_table") => reports::run_nozzle_table(&p)?,
                k if k.eq_ignore_ascii_case("drawing_sheet") => reports::run_drawing_sheet(&p)?,
                k if k.eq_ignore_ascii_case("quote") => reports::run_quote(&p)?,
                k if k.eq_ignore_ascii_case("labels") => reports::run_labels(&p)?,
                k if k.eq_ignore_ascii_case("print_pack") => reports::run_print_pack(&p)?,
                _ => reports::run_bom(&p)?,
            },
            "pv-catalog-lookup" => catalog::lookup(&p)?,
            "pv-refresh" => {
                // 监听器与手动点击共用这个入口：监听器只有 1,000,000 fuel，
                // 不能读整份文档重建树，只写一行提示；点工具栏「刷新」才做全量重建。
                if p.get("links").is_some() {
                    panel::refresh_links_hint()?;
                } else if p.get("design").is_some() {
                    panel::refresh_hint()?;
                } else {
                    panel::refresh()?;
                }
                json!({ "ok": true })
            }
            "pv-inspect" => {
                let is_panel_event = p.get("panel").is_some() || p.get("event").is_some();
                let event_kind = p.get("event").and_then(|v| v.as_str()).unwrap_or("");
                let explicit_row = p
                    .get("row")
                    .or_else(|| p.get("target_row"))
                    .or_else(|| p.get("id"))
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let requested_open_form = p.get("open_form").and_then(|v| v.as_bool());
                let (target_row, open_form) = match explicit_row {
                    Some(r) => {
                        let auto_open = r.starts_with("unmanaged:")
                            || matches!(
                                r,
                                "r_topo" | "r_interf" | "r_tsg21" | "r_mass" | "r_strength"
                            );
                        let open_form = if is_panel_event {
                            // 面板表格点选校核凭证/未纳管行直达对应表单；其余面板事件只更新
                            // 详情与 /edit 编辑表单，避免无界面宿主 forms.open 直接失败。
                            event_kind.eq_ignore_ascii_case("select") && auto_open
                        } else {
                            requested_open_form.unwrap_or(auto_open)
                        };
                        (r.to_string(), open_form)
                    }
                    None => {
                        let is_button_press = !event_kind.eq_ignore_ascii_case("select");
                        (
                            store::pref_get_str("last_selected_row")
                                .or_else(|| store::pref_get_str("panel_edit_row"))
                                .unwrap_or_default(),
                            if is_panel_event {
                                // 面板「编辑当前选中构件参数」按钮点击无 row，允许打开编辑表单
                                is_button_press
                            } else {
                                requested_open_form.unwrap_or(false)
                            },
                        )
                    }
                };
                let (found, form_opened) = panel::inspect_with_options(&target_row, open_form)?;
                json!({ "ok": true, "found": found, "form_opened": form_opened })
            }
            // 工作区进入钩子仅有 1,000,000 fuel / 1s 预算：refresh_workspace_enter 零存储读取，
            // 只写静态占位面板；真实结构树与凭证由工具栏「刷新」或建模提交后加载。
            "pv-ws-enter" => {
                panel::refresh_workspace_enter()?;
                json!({ "ok": true })
            }
            "pv-adopt" => adopt::dispatch(&p)?,
            "pv-adopt-confirm" => adopt::confirm(&p)?,
            "pv-delete" => reconcile::delete_component(&p)?,
            "insert-shell" => {
                reconcile::execute_insert("insert-shell", &p, builders::shell_head::insert_shell)?
            }
            "insert-head" => {
                let mut hp = p.clone();
                let ht = hp
                    .get("head_type")
                    .and_then(|v| v.as_str())
                    .unwrap_or("elliptical")
                    .to_ascii_lowercase();
                if let Some(obj) = hp.as_object_mut() {
                    if ht == "flat" {
                        if !obj.contains_key("thickness_mm") {
                            if let Some(v) = obj.get("nominal_thickness_mm").cloned() {
                                obj.insert("thickness_mm".into(), v);
                            }
                        }
                    } else if !obj.contains_key("nominal_thickness_mm") {
                        if let Some(v) = obj.get("thickness_mm").cloned() {
                            obj.insert("nominal_thickness_mm".into(), v);
                        }
                    }
                }
                match ht.as_str() {
                    "spherical" => reconcile::execute_insert(
                        "insert-head",
                        &hp,
                        builders::shell_head::insert_spherical_head,
                    )?,
                    "dished" => reconcile::execute_insert(
                        "insert-head",
                        &hp,
                        builders::shell_head::insert_dished_head,
                    )?,
                    "flat" => reconcile::execute_insert(
                        "insert-head",
                        &hp,
                        builders::shell_head::insert_flat_head,
                    )?,
                    _ => reconcile::execute_insert(
                        "insert-head",
                        &hp,
                        builders::shell_head::insert_head,
                    )?,
                }
            }
            "insert-cone" => reconcile::execute_insert("insert-cone", &p, builders::cone::insert)?,
            "insert-vessel-flange" => reconcile::execute_insert(
                "insert-vessel-flange",
                &p,
                builders::vessel_flange::insert,
            )?,
            "insert-nozzle" => {
                reconcile::execute_insert("insert-nozzle", &p, builders::nozzle::insert_nozzle)?
            }
            "insert-manhole" => {
                reconcile::execute_insert("insert-manhole", &p, builders::manhole::insert)?
            }
            "insert-repad" => {
                reconcile::execute_insert("insert-repad", &p, builders::repad::insert)?
            }
            "insert-stiffener" => {
                reconcile::execute_insert("insert-stiffener", &p, builders::stiffener::insert)?
            }
            "insert-support" => {
                let st = p
                    .get("support_type")
                    .and_then(|v| v.as_str())
                    .unwrap_or("saddle")
                    .to_ascii_lowercase();
                if st == "saddle" {
                    reconcile::execute_insert("insert-support", &p, builders::saddle::insert)?
                } else {
                    reconcile::execute_insert(
                        "insert-support",
                        &p,
                        builders::vertical_support::insert,
                    )?
                }
            }
            "insert-coil" => reconcile::execute_insert("insert-coil", &p, builders::coil::insert)?,
            "insert-agitator" => reconcile::execute_insert("insert-agitator", &p, builders::agitator::insert)?,
            "insert-tube-bundle" => {
                reconcile::execute_insert("insert-tube-bundle", &p, builders::tube_bundle::insert)?
            }
            "insert-internal" => {
                reconcile::execute_insert("insert-internal", &p, builders::internal::insert)?
            }
            "insert-accessory" => {
                reconcile::execute_insert("insert-accessory", &p, builders::accessory::insert)?
            }
            "pv-sync" => {
                let is_ui_event = p.get("panel").is_some() || p.get("event").is_some();
                let event_kind = p.get("event").and_then(|v| v.as_str()).unwrap_or("");
                let path = p.get("path").and_then(|v| v.as_str()).unwrap_or("");
                if is_ui_event && event_kind.eq_ignore_ascii_case("edit") {
                    // 1) 右侧面板 /nozzles 表格双击行（on_edit: pv-sync）：回填 /edit 编辑表单
                    if let Some(edit_reply) = reconcile::handle_nozzle_table_event(&p)? {
                        edit_reply
                    } else {
                        json!({ "ok": true, "ignored": true })
                    }
                } else if is_ui_event
                    && event_kind.eq_ignore_ascii_case("change")
                    && path.trim_end_matches('/').starts_with("/edit/")
                {
                    // 2) 面板 /edit/* 编辑表单 change 事件：按记起的管口行落盘内联编辑
                    match reconcile::apply_nozzle_form_change(
                        path,
                        p.get("value").unwrap_or(&Value::Null),
                    )? {
                        Some(edit_reply) => edit_reply,
                        None => json!({ "ok": true, "ignored": true }),
                    }
                } else if !is_ui_event && p.get("row").and_then(|v| v.as_str()).is_some() {
                    // 3) 程序化内联编辑调用：{row, column/field, value}
                    if let Some(edit_reply) = reconcile::apply_inline_nozzle_edit(&p)? {
                        edit_reply
                    } else {
                        json!({ "ok": true, "ignored": true })
                    }
                } else {
                    // 前置校验 if_revision 乐观锁，防止存在脏件时绕过并发冲突检测。
                    if let Some(v) = p.get("if_revision").filter(|v| !v.is_null()) {
                        let rev = v
                            .as_u64()
                            .ok_or_else(|| error::invalid("if_revision", "数据修订号必须是非负整数"))?;
                        let _ = store::open(Some(rev))?;
                    }
                    // 2) 可选双向参数回读：从宿主参数表 PV_Di / PV_L / PV_Tn 反向驱动筒节与整机级联
                    let host_param_reply = if p
                        .get("apply_host_params")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false)
                    {
                        reconcile::sync_from_host_parameters()?
                    } else {
                        None
                    };
                    let (reconciled_dirty, reapplied_openings, reconcile_failures) =
                        reconcile::reconcile_pending_and_dirty()?;
                    let mut sync_params = p.clone();
                    if (host_param_reply.is_some()
                        || !reconciled_dirty.is_empty()
                        || !reapplied_openings.is_empty())
                        && sync_params.is_object()
                    {
                        if let Some(obj) = sync_params.as_object_mut() {
                            obj.remove("if_revision");
                        }
                    }
                    let mut out = builders::shell_head::sync_layout(&sync_params)?;
                    if let Some(obj) = out.as_object_mut() {
                        if let Some(hp) = host_param_reply {
                            obj.insert("host_param_sync".into(), hp);
                        }
                        if !reconciled_dirty.is_empty() {
                            obj.insert("reconciled_dirty".into(), json!(reconciled_dirty));
                        }
                        if !reapplied_openings.is_empty() {
                            obj.insert("reapplied_openings".into(), json!(reapplied_openings));
                        }
                        if !reconcile_failures.is_empty() {
                            obj.insert("reconcile_failures".into(), json!(reconcile_failures));
                        }
                    }
                    out
                }
            }
            other => {
                return Err(error::invalid("entry", format!("未知入口 {other}")));
            }
        };
        if batch_entry {
            store::commit_batch()?;
        }
        if !store::is_preview()
            && matches!(
                entry.as_str(),
                "pv-init"
                    | "pv-tech-spec"
                    | "pv-wizard-horizontal-tank"
                    | "pv-batch-nozzle"
                    | "pv-adopt"
                    | "pv-adopt-confirm"
                    | "pv-delete"
                    | "insert-shell"
                    | "insert-head"
                    | "insert-cone"
                    | "insert-vessel-flange"
                    | "insert-nozzle"
                    | "insert-manhole"
                    | "insert-repad"
                    | "insert-stiffener"
                    | "insert-support"
                    | "insert-coil"
                    | "insert-agitator"
                    | "insert-tube-bundle"
                    | "insert-internal"
                    | "insert-accessory"
                    | "pv-sync"
            )
        {
            let used = store::host_calls_used();
            let limit = store::effective_host_call_limit();
            let refresh_res = if used + 4 >= limit {
                panel::refresh_hint()
            } else if entry == "pv-wizard-horizontal-tank" || used + 12 >= limit {
                panel::refresh_fast()
            } else {
                panel::refresh_after_edit()
            };
            if let Err(e) = refresh_res {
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

impl dialog_provider::Guest for SoPv {
    fn update_fields(entry: String, values: String) -> Result<String, PluginError> {
        // 宿主可能复用同一 Wasm 实例：与 execute 一样先清空单次运行态，
        // 避免表单联动读到上一入口遗留的 committed 文档缓存。
        store::begin_run();
        dialogs::update_fields(&entry, &values)
    }
}

export!(SoPv);
