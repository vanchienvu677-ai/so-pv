//! 声明式原位编辑与依赖级联重建引擎（借鉴 vcad 稳定 node_id + cascade 更新机制）。
//!
//! 职责：
//! 1. 当 `insert-*` 传入非空 `edit_id`（且非预览模式）时，按「重建新体 → 恢复原稳定 ID 与槽位顺序 → 删除旧组件」
//!    完成原位替换，彻底告别“改尺寸只能删了重画”；
//! 2. 依赖级联（Cascade）：
//!    - 主构件（筒节/封头/锥段）修改后自动调用 `geometry::sync_layout` 对齐串联坐标；
//!    - 筒节内径 `diameter_mm` 变化时，自动级联更新同径封头与挂靠在该筒节上的鞍座/设备法兰，保持径向一致；
//! 3. 宿主参数表桥接：将整机主控参数（`PV_Di` / `PV_L` / `PV_Tn` / `PV_P`）最佳努力同步至 SolidCraft 原生参数面板。

use crate::accessory;
use crate::coil;
use crate::core::context::{self, EditBuild};
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::geometry;
use crate::internal;
use crate::saddle;
use crate::schema::Document;
use crate::store::{self, cmd};
use crate::vessel_flange;
use serde_json::{json, Map, Value};

pub(crate) fn edit_main_index() -> Option<usize> {
    context::with(|ctx| ctx.edit_build.as_ref().and_then(|edit| edit.main_index))
}

/// 切到父壳体组件执行真实布尔开孔，确保切除特征落在父组件内并真正切穿父体，
/// 完成后再切回原活动组件，避免影响后续子组件变换。
fn execute_parent_opening(
    parent_component: &str,
    restore_component: Option<&str>,
    args: Value,
) -> Result<Option<u64>, PluginError> {
    if !parent_component.is_empty() {
        cmd("component.activate", json!({ "component": parent_component }))?;
    }
    let reply = cmd("solid.cylinder", args)?;
    if let Some(restore) = restore_component.filter(|s| !s.is_empty() && *s != parent_component) {
        cmd("component.activate", json!({ "component": restore }))?;
    }
    Ok(reply.get("feature").and_then(Value::as_u64))
}

/// 原位编辑先删除旧管口及其切孔，再对父件执行新切孔，避免相同位置重复切割。
pub(crate) fn cut_parent_opening(
    parent_component: &str,
    restore_component: Option<&str>,
    args: Value,
) -> Result<Option<u64>, PluginError> {
    let deferred = context::with_mut(|ctx| {
        if let Some(edit) = ctx.edit_build.as_mut() {
            edit.opening = Some((
                parent_component.to_string(),
                restore_component.map(str::to_string),
                args.clone(),
            ));
            true
        } else {
            false
        }
    });
    if deferred {
        Ok(None)
    } else {
        execute_parent_opening(parent_component, restore_component, args)
    }
}

/// 提取可选的 `edit_id` 字段（空字符串视为新建）。
pub fn extract_edit_id(params: &Value) -> Option<String> {
    params
        .get("edit_id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

#[derive(Debug, Clone)]
struct EditSnapshot {
    is_main: bool,
    index: usize,
    old_id: String,
    old_kind: String,
    old_component: Option<String>,
    old_di_mm: Option<f64>,
    girth_ids: Vec<String>,
}

fn is_head_kind(kind: &str) -> bool {
    matches!(
        kind,
        "elliptical_head" | "spherical_head" | "dished_head" | "flat_head"
    )
}

fn main_di_of(params: &Map<String, Value>) -> Option<f64> {
    params.get("diameter_mm").and_then(|v| v.as_f64())
}

fn capture_and_remove_old(
    edit_id: &str,
    if_revision: Option<u64>,
) -> Result<EditSnapshot, PluginError> {
    let mut doc = store::open(if_revision)?;
    let a = doc.assembly_mut();

    if let Some(pos) = a.main_components.iter().position(|c| c.id == edit_id) {
        if a.attachments.iter().any(|att| {
            att.parent_id.as_deref() == Some(edit_id)
                && att.params.get("opening").and_then(Value::as_str) == Some("cut")
        }) {
            return Err(invalid(
                "edit_id",
                "此主构件带有真实开孔，原位重建会丢失开孔或其特征引用",
            ));
        }
        let old = a.main_components.remove(pos);
        // 清理指向该主构件的旧纵焊缝，环焊缝将在后续 sync 中保持一致
        a.welds
            .retain(|w| w.component_id.as_deref() != Some(edit_id));
        let comp = if old.component.is_empty() {
            None
        } else {
            Some(old.component.clone())
        };
        let old_di = main_di_of(&old.params);
        let girth_ids = a
            .welds
            .iter()
            .filter(|w| w.kind == "girth")
            .map(|w| w.id.clone())
            .collect();
        store::save(&mut doc)?;
        return Ok(EditSnapshot {
            is_main: true,
            index: pos,
            old_id: old.id,
            old_kind: old.kind,
            old_component: comp,
            old_di_mm: old_di,
            girth_ids,
        });
    }

    if let Some(pos) = a.attachments.iter().position(|t| t.id == edit_id) {
        let old = a.attachments.remove(pos);
        // 旧版开孔特征挂在父壳体组件内；重建前先按记录的特征 id 删除，
        // 否则原位编辑会留下旧孔并在同一位置再切一刀。
        if let Some(feature) = old.params.get("opening_feature").and_then(Value::as_u64) {
            cmd(
                "selection.delete",
                json!({ "items": [{ "id": feature, "type": "feature" }] }),
            )?;
        }
        a.welds
            .retain(|w| w.attachment_id.as_deref() != Some(edit_id));
        let comp = old.component.clone().filter(|s| !s.is_empty());
        store::save(&mut doc)?;
        return Ok(EditSnapshot {
            is_main: false,
            index: pos,
            old_id: old.id,
            old_kind: old.kind,
            old_component: comp,
            old_di_mm: None,
            girth_ids: Vec::new(),
        });
    }

    Err(invalid(
        "edit_id",
        format!("未找到要原位编辑的构件 ID：{edit_id}"),
    ))
}

/// 将新建记录的 ID 恢复为原稳定 `old_id`，并插回原索引位，保证串联顺序与下游引用不断链。
fn restore_identity_and_slot(snap: &EditSnapshot, new_id: &str) -> Result<(), PluginError> {
    let mut doc = store::open(None)?;
    let a = doc.assembly_mut();
    if snap.is_main {
        let cur_pos = a
            .main_components
            .iter()
            .position(|c| c.id == new_id)
            .ok_or_else(|| invalid("edit_id", "重建未生成主构件记录"))?;
        let mut item = a.main_components.remove(cur_pos);
        item.id = snap.old_id.clone();
        a.main_components.insert(snap.index, item);
        // 原有环焊缝已经引用了稳定 ID；丢弃新建入口为追加构件生成的临时环焊缝。
        a.welds
            .retain(|w| w.kind != "girth" || snap.girth_ids.contains(&w.id));
        for w in &mut a.welds {
            if w.component_id.as_deref() == Some(new_id) {
                w.component_id = Some(snap.old_id.clone());
            }
        }
    } else {
        let cur_pos = a
            .attachments
            .iter()
            .position(|t| t.id == new_id)
            .ok_or_else(|| invalid("edit_id", "重建未生成附属件记录"))?;
        let mut item = a.attachments.remove(cur_pos);
        item.id = snap.old_id.clone();
        a.attachments.insert(snap.index, item);
        for w in &mut a.welds {
            if w.attachment_id.as_deref() == Some(new_id) {
                w.attachment_id = Some(snap.old_id.clone());
            }
        }
    }
    store::save(&mut doc)?;
    Ok(())
}

/// 当筒节直径变化时，级联重建同径封头与挂靠该筒节的鞍座/设备法兰。
fn cascade_shell_diameter(
    shell_id: &str,
    old_di: f64,
    new_di: f64,
) -> Result<(Vec<String>, Vec<Value>), PluginError> {
    if (new_di - old_di).abs() < 1e-3 {
        return Ok((Vec::new(), Vec::new()));
    }
    let Ok(snap) = store::load() else {
        return Ok((Vec::new(), Vec::new()));
    };
    let Some(doc) = snap.document else {
        return Ok((Vec::new(), Vec::new()));
    };
    let Some(a) = doc.assembly() else {
        return Ok((Vec::new(), Vec::new()));
    };

    let mut cascaded = Vec::new();
    let mut failures = Vec::new();

    // 1) 同径封头跟随直径变化
    let matching_heads: Vec<(String, String, Map<String, Value>)> = a
        .main_components
        .iter()
        .filter(|c| {
            is_head_kind(&c.kind)
                && main_di_of(&c.params)
                    .map(|d| (d - old_di).abs() < 1e-3)
                    .unwrap_or(false)
        })
        .map(|c| (c.id.clone(), c.kind.clone(), c.params.clone()))
        .collect();

    for (hid, hkind, mut hparams) in matching_heads {
        hparams.insert("diameter_mm".into(), json!(new_di));
        hparams.remove("body");
        hparams.remove("component_name");
        hparams.remove("if_revision");
        let req = Value::Object(hparams);
        let res = match hkind.as_str() {
            "elliptical_head" => run_cascade_edit(&hid, || geometry::insert_head(&req)),
            "dished_head" => run_cascade_edit(&hid, || geometry::insert_dished_head(&req)),
            "spherical_head" => run_cascade_edit(&hid, || geometry::insert_spherical_head(&req)),
            "flat_head" => run_cascade_edit(&hid, || geometry::insert_flat_head(&req)),
            _ => continue,
        };
        match res? {
            Ok(_) => cascaded.push(hid),
            Err(error) => failures.push(json!({ "id": hid, "error": format!("{error:?}") })),
        }
    }

    // 2) 挂靠该筒节的鞍座 / 设备法兰 / 盘管 / 平台 / 钢直梯 / 工艺内件跟随新直径级联重建
    let matching_atts: Vec<(String, String, Map<String, Value>)> = a
        .attachments
        .iter()
        .filter(|t| {
            t.parent_id.as_deref() == Some(shell_id)
                && matches!(
                    t.kind.as_str(),
                    "saddle"
                        | "vessel_flange"
                        | "heating_coil"
                        | "platform"
                        | "ladder"
                        | "demister"
                        | "packing_support"
                        | "insulation_ring"
                        | "tray_support_ring"
                        | "liquid_distributor"
                        | "liquid_collector"
                )
        })
        .map(|t| (t.id.clone(), t.kind.clone(), t.params.clone()))
        .collect();

    for (aid, akind, mut aparams) in matching_atts {
        aparams.insert("parent_id".into(), json!(shell_id));
        aparams.remove("body");
        aparams.remove("component_name");
        aparams.remove("if_revision");
        aparams.insert("pair_symmetric".into(), json!(false));
        if akind == "vessel_flange" {
            aparams.insert("dn".into(), json!(new_di));
        } else if akind == "saddle" {
            if aparams.get("representation").and_then(|v| v.as_str())
                == Some("standard_nb_t_47065_1")
            {
                for k in [
                    "center_height_mm",
                    "saddle_width_mm",
                    "web_thickness_mm",
                    "base_plate_thickness_mm",
                    "base_width_mm",
                    "wear_plate_thickness_mm",
                ] {
                    aparams.remove(k);
                }
            }
        } else if akind == "heating_coil" {
            let placement = aparams
                .get("placement")
                .and_then(|v| v.as_str())
                .unwrap_or("internal");
            let rec_d = if placement == "external" {
                new_di + 140.0
            } else {
                (new_di - 200.0).max(200.0)
            };
            aparams.insert("coil_diameter_mm".into(), json!(rec_d));
        } else if matches!(
            akind.as_str(),
            "demister" | "packing_support" | "liquid_distributor" | "liquid_collector"
        ) {
            aparams.insert("diameter_mm".into(), json!(new_di));
        }
        let req = Value::Object(aparams);
        let res = match akind.as_str() {
            "saddle" => run_cascade_edit(&aid, || saddle::insert(&req)),
            "vessel_flange" => run_cascade_edit(&aid, || vessel_flange::insert(&req)),
            "heating_coil" => run_cascade_edit(&aid, || coil::insert(&req)),
            "platform" | "ladder" => run_cascade_edit(&aid, || accessory::insert(&req)),
            _ => run_cascade_edit(&aid, || internal::insert(&req)),
        };
        match res? {
            Ok(_) => cascaded.push(aid),
            Err(error) => failures.push(json!({ "id": aid, "error": format!("{error:?}") })),
        }
    }

    Ok((cascaded, failures))
}

fn run_in_place_edit(
    edit_id: &str,
    if_revision: Option<u64>,
    builder: impl FnOnce() -> Result<Value, PluginError>,
) -> Result<(EditSnapshot, Value), PluginError> {
    let snap = capture_and_remove_old(edit_id, if_revision)?;
    context::with_mut(|ctx| {
        ctx.edit_build = Some(EditBuild {
            main_index: snap.is_main.then_some(snap.index),
            opening: None,
        });
    });
    let result = builder();
    let edit = context::with_mut(|ctx| ctx.edit_build.take()).unwrap_or_default();
    let mut reply = result?;
    let new_id = reply
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| invalid("edit_id", "重建未返回构件 ID"))?;
    restore_identity_and_slot(&snap, new_id)?;
    apply_vertical_orientation_if_needed(&mut reply, false)?;
    if let Some(name) = &snap.old_component {
        delete_old_component_best_effort(name)?;
    }
    if let Some((parent_comp, restore_comp, opening)) = edit.opening {
        let feature = execute_parent_opening(&parent_comp, restore_comp.as_deref(), opening)?;
        if let Some(feature) = feature {
            let mut doc = store::open(None)?;
            if let Some(att) = doc
                .assembly_mut()
                .attachments
                .iter_mut()
                .find(|att| att.id == snap.old_id)
            {
                att.params.insert("opening_feature".into(), json!(feature));
                let revision = store::save(&mut doc)?;
                reply["data_revision"] = json!(revision);
            }
        }
    }
    reply["id"] = json!(snap.old_id);
    reply["edited"] = json!(true);
    Ok((snap, reply))
}

/// 删除原位编辑前的旧组件；若用户已在模型中手动删改过该组件，则记录警告并放行，避免阻塞修复重建。
fn delete_old_component_best_effort(name: &str) -> Result<(), PluginError> {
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

fn run_cascade_edit(
    edit_id: &str,
    builder: impl FnOnce() -> Result<Value, PluginError>,
) -> Result<Result<(EditSnapshot, Value), PluginError>, PluginError> {
    // 这些级联只重建封头/附件，删除旧组件后没有父件切孔等后续写操作。
    geometry::try_with_rollback(|| run_in_place_edit(edit_id, None, builder))
}

/// 将立式容器经过 -90° Y 轴旋转后的主构件/附属件 `+X` 坐标同步写入 `start_z_mm` / `abs_z_mm`，
/// 保证后续 `pv-sync` 重排、干涉检查与右侧面板标高一致。返回是否发生了字段补写。
pub fn sync_vertical_z_metadata(doc: &mut Document) -> bool {
    let mut changed = false;
    let a = doc.assembly_mut();
    for mc in &mut a.main_components {
        if mc.params.get("start_z_mm").is_none() {
            if let Some(sx) = mc.params.get("start_x_mm").and_then(|v| v.as_f64()) {
                mc.params.insert("start_z_mm".into(), json!(sx));
                changed = true;
            }
        }
    }
    for att in &mut a.attachments {
        if att.params.get("abs_z_mm").is_none() {
            if let Some(ax) = att.params.get("abs_x_mm").and_then(|v| v.as_f64()) {
                att.params.insert("abs_z_mm".into(), json!(ax));
                if att.params.get("elevation_datum").is_none() {
                    att.params
                        .insert("elevation_datum".into(), json!("vessel_base"));
                }
                if att.params.get("elevation_mm").is_none() {
                    att.params.insert("elevation_mm".into(), json!(ax));
                }
                changed = true;
            }
        }
    }
    changed
}

/// 若当前装配为立式（vertical），将刚在标准 +X 坐标系中建好的构件全部实体绕 Y 轴旋转 -90°（+X → +Z），
/// 并在正式运行模式下同步写回立式标高字段 `start_z_mm` / `abs_z_mm`。
fn apply_vertical_orientation_if_needed(reply: &mut Value, preview: bool) -> Result<(), PluginError> {
    let snap = store::load()?;
    let Some(mut doc) = snap.document else {
        return Ok(());
    };
    let is_vert = doc
        .assembly()
        .map(|a| a.orientation.eq_ignore_ascii_case("vertical"))
        .unwrap_or(false);
    if !is_vert {
        return Ok(());
    }

    // 收集本次新建/重建关联的全部组件名（兼顾单组件、管束 bundle_name 与成对鞍座 ids）。
    let mut comp_names: Vec<String> = Vec::new();
    let mut push_comp = |name: &str| {
        if !name.is_empty() && !comp_names.iter().any(|s| s == name) {
            comp_names.push(name.to_string());
        }
    };
    if let Some(c) = reply.get("component").and_then(Value::as_str) {
        push_comp(c);
    }
    if let Some(c) = reply.get("bundle_name").and_then(Value::as_str) {
        push_comp(c);
    }
    if let (Some(a), Some(ids)) = (doc.assembly(), reply.get("ids").and_then(Value::as_array)) {
        for id in ids.iter().filter_map(Value::as_str) {
            if let Some(mc) = a.main_components.iter().find(|c| c.id == id) {
                push_comp(&mc.component);
            }
            if let Some(att) = a.attachments.iter().find(|t| t.id == id) {
                if let Some(comp) = att.component.as_deref() {
                    push_comp(comp);
                }
            }
        }
    }

    let mut rotated_any = false;
    if !comp_names.is_empty() {
        if let Ok(list) = cmd("component.list", json!({ "compact": true, "bodies": true })) {
            if let Some(arr) = list.get("components").and_then(Value::as_array) {
                for cname in &comp_names {
                    if let Some(bodies) = arr
                        .iter()
                        .find(|item| item.get("name").and_then(Value::as_str) == Some(cname))
                        .and_then(|item| item.get("bodies").and_then(Value::as_array))
                    {
                        let brefs: Vec<&str> = bodies.iter().filter_map(Value::as_str).collect();
                        if !brefs.is_empty() {
                            let _ = cmd("component.activate", json!({ "component": cname }));
                            geometry::rotate_vertical_bodies(&brefs)?;
                            rotated_any = true;
                        }
                    }
                }
                if rotated_any {
                    let _ = cmd("component.activate", json!({ "component": 0 }));
                }
            }
        }
    }

    if !rotated_any {
        if let Some(body) = reply
            .get("body")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        {
            if let Some(cname) = comp_names.first() {
                let _ = cmd("component.activate", json!({ "component": cname }));
            }
            geometry::rotate_vertical_bodies(&[body])?;
            if !comp_names.is_empty() {
                let _ = cmd("component.activate", json!({ "component": 0 }));
            }
        }
    }

    if !preview && sync_vertical_z_metadata(&mut doc) {
        let rev = store::save(&mut doc)?;
        reply["data_revision"] = json!(rev);
    }
    Ok(())
}

/// 插入入口共用的原位编辑与串联重排逻辑。
pub fn execute_insert<F>(entry: &str, params: &Value, builder: F) -> Result<Value, PluginError>
where
    F: FnOnce(&Value) -> Result<Value, PluginError>,
{
    let preview = store::is_preview();
    let Some(edit_id) = extract_edit_id(params).filter(|_| !preview) else {
        let mut reply = builder(params)?;
        apply_vertical_orientation_if_needed(&mut reply, preview)?;
        if !preview {
            if let Some(cid) = reply
                .get("id")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
            {
                store::pref_set_str("last_selected_row", cid);
            }
            sync_host_parameters_best_effort();
        }
        return Ok(reply);
    };

    let if_revision = params
        .get("if_revision")
        .filter(|value| !value.is_null())
        .map(|value| {
            value
                .as_u64()
                .ok_or_else(|| invalid("if_revision", "数据修订号应为非负整数"))
        })
        .transpose()?;
    let mut clean_params = params.clone();
    if let Some(obj) = clean_params.as_object_mut() {
        obj.remove("if_revision");
        obj.remove("edit_id");
    }

    let (snap, mut reply) = run_in_place_edit(&edit_id, if_revision, || builder(&clean_params))?;
    let (cascaded, cascade_failures) = match (
        snap.old_di_mm,
        clean_params.get("diameter_mm").and_then(Value::as_f64),
    ) {
        (Some(old_di), Some(new_di)) if snap.old_kind == "shell" => {
            cascade_shell_diameter(&snap.old_id, old_di, new_di)?
        }
        _ => (Vec::new(), Vec::new()),
    };
    if snap.is_main || entry == "insert-shell" {
        geometry::sync_layout(&json!({}))?;
    }
    let document = store::open(None)?;
    reply["data_revision"] = json!(document.data_revision);
    store::pref_set_str("last_selected_row", &snap.old_id);

    if let Some(obj) = reply.as_object_mut() {
        if !cascaded.is_empty() {
            obj.insert("cascaded_ids".into(), json!(cascaded));
        }
        if !cascade_failures.is_empty() {
            obj.insert("cascade_failures".into(), json!(cascade_failures));
        }
        if let Some(ref old_c) = snap.old_component {
            obj.insert("replaced_component".into(), json!(old_c));
        }
    }
    sync_host_parameters_best_effort();
    Ok(reply)
}

/// 将设备主控参数（PV_Di / PV_L / PV_Tn / PV_P）最佳努力同步到 SolidCraft 原生参数表。
pub fn sync_host_parameters_best_effort() {
    let Ok(snap) = store::load() else {
        return;
    };
    let Some(doc) = snap.document else {
        return;
    };
    let Some(a) = doc.assembly() else {
        return;
    };
    let Some(sh) = a.main_components.iter().find(|c| c.kind == "shell") else {
        return;
    };
    let di = sh.params.get("diameter_mm").and_then(|v| v.as_f64());
    let len: f64 = a
        .main_components
        .iter()
        .filter(|c| c.kind == "shell")
        .filter_map(|c| c.params.get("length_mm").and_then(|v| v.as_f64()))
        .sum();
    let tn = sh
        .params
        .get("nominal_thickness_mm")
        .and_then(|v| v.as_f64());
    let p_mpa = doc
        .tech_spec
        .chambers
        .iter()
        .filter_map(|c| c.design_pressure_mpa)
        .reduce(f64::max);

    let mut pairs: Vec<(&str, f64, &str)> = Vec::new();
    if let Some(v) = di {
        pairs.push(("PV_Di", v, "mm"));
    }
    if len > 0.0 {
        pairs.push(("PV_L", len, "mm"));
    }
    if let Some(v) = tn {
        pairs.push(("PV_Tn", v, "mm"));
    }
    if let Some(v) = p_mpa {
        pairs.push(("PV_P", v, "MPa"));
    }
    for (name, val, unit) in pairs {
        let expr = if unit == "mm" {
            format!("{val:.1} mm")
        } else {
            format!("{val:.3}")
        };
        if cmd(
            "parameters.change",
            json!({ "name": name, "expression": expr }),
        )
        .is_err()
        {
            let _ = cmd(
                "parameters.add",
                json!({ "name": name, "expression": expr }),
            );
        }
    }
}

/// 供单元测试：提取受筒节直径变化影响的下游构件 ID 列表（纯函数）。
#[cfg(test)]
pub fn dependent_ids_for_shell_diameter(
    doc: &Document,
    shell_id: &str,
    old_di: f64,
) -> Vec<String> {
    let Some(a) = doc.assembly() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for c in &a.main_components {
        if is_head_kind(&c.kind)
            && main_di_of(&c.params)
                .map(|d| (d - old_di).abs() < 1e-3)
                .unwrap_or(false)
        {
            out.push(c.id.clone());
        }
    }
    for t in &a.attachments {
        if t.parent_id.as_deref() == Some(shell_id)
            && matches!(t.kind.as_str(), "saddle" | "vessel_flange")
        {
            out.push(t.id.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{Attachment, Document, MainComponent};
    use serde_json::{json, Map};
    use std::{cell::RefCell, rc::Rc};

    #[test]
    fn failed_cascade_keeps_previous_component_and_document() {
        let mut document = Document::default();
        document.assembly_mut().main_components.push(MainComponent {
            id: "shell_1".into(),
            kind: "shell".into(),
            component: "OLD_SHELL".into(),
            params: Map::new(),
            extra: Map::new(),
        });
        let before = json!(document);
        let current = Rc::new(RefCell::new(before.clone()));
        let deleted = Rc::new(RefCell::new(Vec::new()));
        let next_id = Rc::new(RefCell::new(1_u64));
        let result = store::with_test_commands(
            {
                let current = Rc::clone(&current);
                let deleted = Rc::clone(&deleted);
                move |command, args| match command {
                    "storage.get" => Ok(json!({ "document": *current.borrow(), "format": 2 })),
                    "storage.set" => {
                        *current.borrow_mut() = args["document"].clone();
                        Ok(Value::Null)
                    }
                    "component.create" => {
                        let mut id = next_id.borrow_mut();
                        *id += 1;
                        Ok(json!({ "component": *id }))
                    }
                    "component.rename" => Ok(Value::Null),
                    "component.delete" => {
                        deleted.borrow_mut().push(args["component"].clone());
                        Ok(Value::Null)
                    }
                    _ => panic!("未预期的宿主命令 {command}"),
                }
            },
            || {
                run_cascade_edit("shell_1", || {
                    assert!(store::open(None)?
                        .assembly()
                        .unwrap()
                        .main_components
                        .is_empty());
                    assert!(deleted.borrow().is_empty());
                    geometry::create_component("FIRST")?;
                    geometry::create_component("SECOND")?;
                    Err(invalid("length_mm", "模拟重建失败"))
                })
            },
        );
        assert!(matches!(result, Ok(Err(PluginError::InvalidInput(_)))));
        assert_eq!(*current.borrow(), before);
        assert_eq!(*deleted.borrow(), vec![json!(3), json!(2)]);
    }

    #[test]
    fn extract_edit_id_handles_blank_and_valid() {
        assert_eq!(extract_edit_id(&json!({})), None);
        assert_eq!(extract_edit_id(&json!({ "edit_id": "   " })), None);
        assert_eq!(
            extract_edit_id(&json!({ "edit_id": " shell_1 " })),
            Some("shell_1".to_string())
        );
    }

    #[test]
    fn dependent_ids_finds_matching_heads_and_shell_attachments() {
        let mut doc = Document::default();
        let a = doc.assembly_mut();
        a.main_components.push(MainComponent {
            id: "head_1".into(),
            kind: "elliptical_head".into(),
            component: "HEAD_1".into(),
            params: json!({ "diameter_mm": 1600.0 })
                .as_object()
                .cloned()
                .unwrap(),
            extra: Map::new(),
        });
        a.main_components.push(MainComponent {
            id: "shell_1".into(),
            kind: "shell".into(),
            component: "SHELL_1".into(),
            params: json!({ "diameter_mm": 1600.0 })
                .as_object()
                .cloned()
                .unwrap(),
            extra: Map::new(),
        });
        a.attachments.push(Attachment {
            id: "saddle_1".into(),
            kind: "saddle".into(),
            parent_id: Some("shell_1".into()),
            component: Some("SADDLE_1".into()),
            params: Map::new(),
            extra: Map::new(),
        });
        let deps = dependent_ids_for_shell_diameter(&doc, "shell_1", 1600.0);
        assert_eq!(deps, vec!["head_1".to_string(), "saddle_1".to_string()]);
    }

    #[test]
    fn cut_parent_opening_activates_parent_then_restores_child() {
        let log = Rc::new(RefCell::new(Vec::<(String, Value)>::new()));
        let res = store::with_test_commands(
            {
                let log = Rc::clone(&log);
                move |command, args| {
                    log.borrow_mut().push((command.to_string(), args));
                    Ok(Value::Null)
                }
            },
            || {
                cut_parent_opening(
                    "SHELL_DN2400_c5",
                    Some("MANHOLE_M1_DN500_c95"),
                    json!({
                        "radius": 265.0,
                        "height": 143.0,
                        "operation": "cut",
                        "targets": ["SHELL_DN2400_Body_5"],
                    }),
                )
            },
        );
        assert!(res.is_ok());
        let calls = log.borrow();
        assert_eq!(calls.len(), 3);
        assert_eq!(calls[0].0, "component.activate");
        assert_eq!(calls[0].1["component"], json!("SHELL_DN2400_c5"));
        assert_eq!(calls[1].0, "solid.cylinder");
        assert_eq!(calls[1].1["targets"], json!(["SHELL_DN2400_Body_5"]));
        assert_eq!(calls[2].0, "component.activate");
        assert_eq!(calls[2].1["component"], json!("MANHOLE_M1_DN500_c95"));
    }

    #[test]
    fn delete_old_component_tolerates_missing_component() {
        let ok_res = store::with_test_commands(
            |_, _| Err(invalid("component", "no component 'SHELL_OLD'")),
            || delete_old_component_best_effort("SHELL_OLD"),
        );
        assert!(ok_res.is_ok());

        let err_res = store::with_test_commands(
            |_, _| Err(crate::error::failed("component.delete", "host internal failure")),
            || delete_old_component_best_effort("SHELL_OLD"),
        );
        assert!(err_res.is_err());
    }

    #[test]
    fn vertical_orientation_rotates_all_component_bodies_and_syncs_z_metadata() {
        let mut doc = Document::default();
        doc.assembly_mut().orientation = "vertical".into();
        doc.assembly_mut().attachments.push(Attachment {
            id: "nozzle_1".into(),
            kind: "nozzle_manhole".into(),
            parent_id: Some("shell_1".into()),
            component: Some("NOZZLE_N1_c2".into()),
            params: json!({ "abs_x_mm": 1200.0 })
                .as_object()
                .cloned()
                .unwrap(),
            extra: Map::new(),
        });
        let stored = Rc::new(RefCell::new(json!(doc)));
        let moved_bodies = Rc::new(RefCell::new(Vec::<Value>::new()));
        let mut reply = json!({
            "ok": true,
            "id": "nozzle_1",
            "component": "NOZZLE_N1_c2",
            "body": "NOZZLE_N1_Body_2",
        });

        let res = store::with_test_commands(
            {
                let stored = Rc::clone(&stored);
                let moved_bodies = Rc::clone(&moved_bodies);
                move |command, args| match command {
                    "storage.get" => Ok(json!({ "document": *stored.borrow(), "format": 2 })),
                    "storage.set" => {
                        *stored.borrow_mut() = args["document"].clone();
                        Ok(Value::Null)
                    }
                    "component.list" => Ok(json!({
                        "components": [{
                            "name": "NOZZLE_N1_c2",
                            "bodies": ["NOZZLE_N1_Body_2", "NOZZLE_N1_Blind_2"]
                        }]
                    })),
                    "component.activate" => Ok(Value::Null),
                    "solid.move" => {
                        moved_bodies.borrow_mut().push(args["bodies"].clone());
                        Ok(Value::Null)
                    }
                    _ => panic!("未预期命令 {command}"),
                }
            },
            || apply_vertical_orientation_if_needed(&mut reply, false),
        );
        assert!(res.is_ok());
        assert_eq!(
            *moved_bodies.borrow(),
            vec![json!(["NOZZLE_N1_Body_2", "NOZZLE_N1_Blind_2"])]
        );
        let updated: Document = serde_json::from_value(stored.borrow().clone()).unwrap();
        let att = &updated.assembly().unwrap().attachments[0];
        assert_eq!(att.params.get("abs_z_mm"), Some(&json!(1200.0)));
        assert_eq!(att.params.get("elevation_mm"), Some(&json!(1200.0)));
        assert_eq!(
            att.params.get("elevation_datum"),
            Some(&json!("vessel_base"))
        );
    }
}
