//! 声明式原位编辑与依赖级联重建引擎（借鉴 vcad 稳定 node_id + cascade 更新机制）。
//!
//! 职责：
//! 1. 当 `insert-*` 传入非空 `edit_id`（且非预览模式）时，按「重建新体 → 恢复原稳定 ID 与槽位顺序 → 删除旧组件」
//!    完成原位替换，彻底告别“改尺寸只能删了重画”；
//! 2. 依赖级联（Cascade）：
//!    - 主构件（筒节/封头/锥段）修改后自动调用 `geometry::sync_layout` 对齐串联坐标；
//!    - 筒节内径 `diameter_mm` 变化时，自动级联更新同径封头与挂靠在该筒节上的鞍座/设备法兰，保持径向一致；
//! 3. 宿主参数表桥接：将整机主控参数（`PV_Di` / `PV_L` / `PV_Tn` / `PV_P`）最佳努力同步至 SolidCraft 原生参数面板。

use crate::builders::{
    accessory, coil, internal, manhole, nozzle, repad, saddle, shell_head, stiffener, tube_bundle,
    vertical_support, vessel_flange,
};
use crate::core::cad_ops;
use crate::core::context::{self, EditBuild};
use crate::core::pipeline::radial_dir;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::parent_resolve::{head_outer_surface_x, resolve_axial_x, resolve_parent};
use crate::schema::Document;
use crate::store::{self, cmd};
use serde_json::{json, Map, Value};
use std::collections::HashMap;


mod cascade;
mod delete;
mod host_params;
mod inline_edit;
mod orientation;

pub use cascade::reconcile_pending_and_dirty;
pub use delete::delete_component;
pub use host_params::{sync_from_host_parameters, sync_host_parameters_best_effort};
pub use inline_edit::{apply_inline_nozzle_edit, apply_nozzle_form_change, handle_nozzle_table_event};
pub use orientation::{rotate_components_to_vertical, switch_orientation, sync_vertical_z_metadata};

use cascade::*;
use delete::*;
#[cfg(test)]
use host_params::*;
#[cfg(test)]
use inline_edit::*;
use orientation::*;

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
/// 当父壳体已在立式 `+Z` 坐标系（非向导延迟旋转模式）时，自动将开孔圆柱坐标绕 Y 轴 `-90°` 变换至 `+Z`。
pub(crate) fn cut_parent_opening(
    parent_component: &str,
    restore_component: Option<&str>,
    mut args: Value,
) -> Result<Option<u64>, PluginError> {
    let deferred_vertical = context::with(|ctx| ctx.defer_vertical_transform);
    if !deferred_vertical && is_vertical_assembly() {
        rotate_opening_args_to_vertical(&mut args);
    }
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
struct CutChildSpec {
    att_id: String,
    params: Map<String, Value>,
}


#[derive(Debug, Clone)]
struct EditSnapshot {
    is_main: bool,
    index: usize,
    old_id: String,
    old_kind: String,
    old_component: Option<String>,
    old_opening_feature: Option<u64>,
    old_di_mm: Option<f64>,
    old_len_mm: Option<f64>,
    old_thk_mm: Option<f64>,
    old_tag: Option<String>,
    old_parent_id: Option<String>,
    girth_ids: Vec<String>,
    cut_children: Vec<CutChildSpec>,
}


fn is_head_kind(kind: &str) -> bool {
    matches!(
        kind,
        "elliptical_head" | "spherical_head" | "dished_head" | "flat_head"
    )
}


fn main_di_of(params: &Map<String, Value>) -> Option<f64> {
    let d = params.get("diameter_mm").and_then(|v| v.as_f64())?;
    let basis = params
        .get("diameter_basis")
        .and_then(Value::as_str)
        .unwrap_or("ID");
    if basis.eq_ignore_ascii_case("OD") {
        let t = params
            .get("nominal_thickness_mm")
            .or_else(|| params.get("thickness_mm"))
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        Some(d - 2.0 * t)
    } else {
        Some(d)
    }
}


/// 按 `diameter_basis` 把内径写回 `diameter_mm`（OD 基准存外径 d = Di + 2t）。
fn set_params_di(params: &mut Map<String, Value>, di: f64) {
    let basis = params
        .get("diameter_basis")
        .and_then(Value::as_str)
        .unwrap_or("ID")
        .to_string();
    let d = if basis.eq_ignore_ascii_case("OD") {
        let t = params
            .get("nominal_thickness_mm")
            .or_else(|| params.get("thickness_mm"))
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        di + 2.0 * t
    } else {
        di
    };
    params.insert("diameter_mm".into(), json!(d));
}


fn capture_and_remove_old(
    edit_id: &str,
    if_revision: Option<u64>,
) -> Result<EditSnapshot, PluginError> {
    let mut doc = store::open(if_revision)?;
    let a = doc.assembly_mut();

    if let Some(pos) = a.main_components.iter().position(|c| c.id == edit_id) {
        // 收集挂靠在该主构件上的真实开孔附属件，重建后三阶段自动复现开孔并回写新特征 ID。
        let mut cut_children = Vec::new();
        for att in &mut a.attachments {
            if att.parent_id.as_deref() == Some(edit_id)
                && att.params.get("opening").and_then(Value::as_str) == Some("cut")
            {
                cut_children.push(CutChildSpec {
                    att_id: att.id.clone(),
                    params: att.params.clone(),
                });
                att.params.remove("opening_feature");
            }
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
        let old_len = old.params.get("length_mm").and_then(Value::as_f64);
        let old_thk = old
            .params
            .get("nominal_thickness_mm")
            .or_else(|| old.params.get("thickness_mm"))
            .and_then(Value::as_f64);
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
            old_opening_feature: None,
            old_di_mm: old_di,
            old_len_mm: old_len,
            old_thk_mm: old_thk,
            old_tag: None,
            old_parent_id: None,
            girth_ids,
            cut_children,
        });
    }

    if let Some(pos) = a.attachments.iter().position(|t| t.id == edit_id) {
        let old = a.attachments.remove(pos);
        // 旧开孔特征先暂存至快照，等重建与复原全部成功后才删除，确保失败回滚时不永久损毁父壳体。
        let old_opening_feature = old.params.get("opening_feature").and_then(Value::as_u64);
        a.welds
            .retain(|w| w.attachment_id.as_deref() != Some(edit_id));
        let comp = old.component.clone().filter(|s| !s.is_empty());
        let old_tag = old
            .params
            .get("tag")
            .and_then(Value::as_str)
            .map(str::to_string);
        let old_parent_id = old.parent_id.clone();
        store::save(&mut doc)?;
        return Ok(EditSnapshot {
            is_main: false,
            index: pos,
            old_id: old.id,
            old_kind: old.kind,
            old_component: comp,
            old_opening_feature,
            old_di_mm: None,
            old_len_mm: None,
            old_thk_mm: None,
            old_tag,
            old_parent_id,
            girth_ids: Vec::new(),
            cut_children: Vec::new(),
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


/// 在主构件上按记录参数自动复现所有真实开孔并回写新 `opening_feature`。
/// 当 `parent_is_vertical == true` 时（例如 `pv-sync` 对已旋转至 `+Z` 轴的立式父壳体补切），
/// 自动按绕 Y 轴 `-90°` 映射 `(x, y, z) -> (-z, y, x)` 变换切除圆柱起点与轴向。
fn reapply_parent_openings(
    parent_id: &str,
    cut_children: &[CutChildSpec],
    parent_is_vertical: bool,
) -> Result<(Vec<String>, Vec<Value>), PluginError> {
    if cut_children.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let mut doc = store::open(None)?;
    let (parent, _) = resolve_parent(
        &doc,
        parent_id,
        &[
            "shell",
            "elliptical_head",
            "spherical_head",
            "dished_head",
            "flat_head",
            "cone",
        ],
        "开孔复现仅支持筒节、封头或锥段",
    )?;
    let Some(pbody) = parent.body.clone() else {
        return Ok((Vec::new(), Vec::new()));
    };
    let parent_component = parent.component.clone();
    let di = parent.di_mm;
    let t = parent.thickness_mm;

    let mut reapplied = Vec::new();
    let mut failures = Vec::new();

    for child in cut_children {
        let p = &child.params;
        let od = p
            .get("pipe_od_mm")
            .and_then(Value::as_f64)
            .or_else(|| p.get("dn").and_then(Value::as_f64).map(|dn| dn + 14.0))
            .unwrap_or(114.3);
        let is_forged = p.get("forged_neck").and_then(Value::as_bool) == Some(true);
        let cut_r = if is_forged {
            p.get("forged_large_od_mm")
                .and_then(Value::as_f64)
                .map(|v| v * 0.5)
                .unwrap_or(od * 0.5)
        } else {
            od * 0.5
        };
        let angle_deg = p.get("angle_deg").and_then(Value::as_f64).unwrap_or(0.0);

        let geom = if parent.kind == "shell" || parent.kind == "cone" {
            let axial_ref = p
                .get("axial_ref")
                .and_then(Value::as_str)
                .unwrap_or("left_tl");
            let x_abs = if let Some(pos) = p.get("axial_pos_mm").and_then(Value::as_f64) {
                resolve_axial_x(&parent.slot, axial_ref, pos, "父件")
            } else if let Some(ax) = p.get("abs_x_mm").and_then(Value::as_f64) {
                Ok(ax)
            } else {
                Ok(parent.slot.start_mm + parent.slot.length_mm * 0.5)
            };
            x_abs.map(|x| {
                let local_di = if parent.kind == "cone" {
                    let frac = if parent.direction.eq_ignore_ascii_case("-X") {
                        (parent.slot.end_mm() - x) / parent.slot.length_mm.max(1.0)
                    } else {
                        (x - parent.slot.start_mm) / parent.slot.length_mm.max(1.0)
                    }
                    .clamp(0.0, 1.0);
                    parent.cone_large_di_mm
                        + (parent.cone_small_di_mm - parent.cone_large_di_mm) * frac
                } else {
                    di
                };
                let d = radial_dir(angle_deg);
                let r_out = local_di * 0.5 + t;
                let surface = [x, d[1] * r_out, d[2] * r_out];
                let sagitta = if r_out > cut_r {
                    r_out - (r_out * r_out - cut_r * cut_r).sqrt()
                } else {
                    0.0
                };
                let inward = (sagitta + t + 40.0).min(local_di * 0.45);
                (surface, d, inward)
            })
        } else {
            let offset = p
                .get("radial_offset_mm")
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            let sign = if parent.direction.eq_ignore_ascii_case("-X") {
                -1.0
            } else {
                1.0
            };
            let d_rad = radial_dir(angle_deg);
            let x_surf = head_outer_surface_x(&parent, offset);
            let surface = [x_surf, d_rad[1] * offset, d_rad[2] * offset];
            let d = [sign, 0.0, 0.0];
            let inward = (t + 40.0).min(di * 0.45);
            Ok((surface, d, inward))
        };

        let res = match geom {
            Ok((surface, d, inward)) => {
                let outward = 60.0;
                let base_h = [
                    surface[0] - d[0] * inward,
                    surface[1] - d[1] * inward,
                    surface[2] - d[2] * inward,
                ];
                let (base, axis) = if parent_is_vertical {
                    ([-base_h[2], base_h[1], base_h[0]], [-d[2], d[1], d[0]])
                } else {
                    (base_h, d)
                };
                execute_parent_opening(
                    &parent_component,
                    None,
                    json!({
                        "radius": cut_r,
                        "height": inward + outward,
                        "base": base,
                        "axis": axis,
                        "operation": "cut",
                        "targets": [pbody],
                    }),
                )
            }
            Err(e) => Err(e),
        };

        match res {
            Ok(feature) => {
                if let Some(att) = doc
                    .assembly_mut()
                    .attachments
                    .iter_mut()
                    .find(|a| a.id == child.att_id)
                {
                    att.params.insert("opening".into(), json!("cut"));
                    if let Some(fid) = feature {
                        att.params.insert("opening_feature".into(), json!(fid));
                    }
                }
                reapplied.push(child.att_id.clone());
            }
            Err(err) => {
                if let Some(att) = doc
                    .assembly_mut()
                    .attachments
                    .iter_mut()
                    .find(|a| a.id == child.att_id)
                {
                    att.params.insert("opening".into(), json!("pending"));
                    att.params.remove("opening_feature");
                }
                failures.push(json!({ "id": child.att_id, "error": format!("{err:?}") }));
            }
        }
    }

    let _ = cmd("component.activate", json!({ "component": 0 }));
    store::save(&mut doc)?;
    Ok((reapplied, failures))
}


fn run_in_place_edit(
    edit_id: &str,
    if_revision: Option<u64>,
    reapply_openings: bool,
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
    // 主构件带真实开孔时，在立式旋转前（标准 +X 建模系）复现所有布尔开孔，随后随壳体一起旋转至立式。
    if reapply_openings && snap.is_main && !snap.cut_children.is_empty() {
        let (reapplied, op_failures) =
            reapply_parent_openings(&snap.old_id, &snap.cut_children, false)?;
        if let Some(obj) = reply.as_object_mut() {
            if !reapplied.is_empty() {
                obj.insert("reapplied_openings".into(), json!(reapplied));
            }
            if !op_failures.is_empty() {
                obj.insert("opening_failures".into(), json!(op_failures));
            }
        }
    }
    apply_vertical_orientation_if_needed(&mut reply, false)?;
    // 所有可失败的建模与身份复原完成后，再按顺序清理旧开孔 → 切新孔 → 删除旧组件，
    // 最大限度保障 try_with_rollback 失败回滚时不会永久损毁旧模型。
    if let Some(feature) = snap.old_opening_feature {
        delete_opening_feature_best_effort(feature)?;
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
    if let Some(name) = &snap.old_component {
        delete_old_component_best_effort(name)?;
    }
    reply["id"] = json!(snap.old_id);
    reply["edited"] = json!(true);
    Ok((snap, reply))
}


fn run_cascade_edit(
    edit_id: &str,
    builder: impl FnOnce() -> Result<Value, PluginError>,
) -> Result<Result<(EditSnapshot, Value), PluginError>, PluginError> {
    // 级联重建封头与附件时自动保留封头上的真实开孔。
    cad_ops::try_with_rollback(|| run_in_place_edit(edit_id, None, true, builder))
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

    // 若本次为筒节直径或壁厚变更，挂靠管口/人孔将由级联阶段按新参数重建并重新开孔，
    // 因此仅在径/厚均未变时直接复现旧开孔，避免重复切孔。
    let shell_nozzles_will_rebuild = entry == "insert-shell"
        && store::with_document(|doc| {
            doc.and_then(|d| d.assembly())
                .and_then(|a| a.main_components.iter().find(|c| c.id == edit_id))
                .map(|c| {
                    let di_diff = clean_params
                        .as_object()
                        .and_then(main_di_of)
                        .zip(main_di_of(&c.params))
                        .map(|(n, o)| (n - o).abs() >= 1e-3)
                        .unwrap_or(false);
                    let thk_diff = clean_params
                        .get("nominal_thickness_mm")
                        .and_then(Value::as_f64)
                        .zip(c.params.get("nominal_thickness_mm").and_then(Value::as_f64))
                        .map(|(n, o)| (n - o).abs() >= 1e-3)
                        .unwrap_or(false);
                    di_diff || thk_diff
                })
                .unwrap_or(false)
        })
        .unwrap_or(false);

    let (snap, mut reply) = cad_ops::try_with_rollback(|| {
        run_in_place_edit(
            &edit_id,
            if_revision,
            !shell_nozzles_will_rebuild,
            || builder(&clean_params),
        )
    })??;

    let mut cascaded = Vec::new();
    let mut cascade_failures = Vec::new();
    let mut deferred_ids = Vec::new();

    if snap.old_kind == "shell" {
        let new_di = clean_params.as_object().and_then(main_di_of);
        let new_len = clean_params.get("length_mm").and_then(Value::as_f64);
        let new_thk = clean_params
            .get("nominal_thickness_mm")
            .and_then(Value::as_f64);
        let di_changed = snap
            .old_di_mm
            .zip(new_di)
            .map(|(o, n)| (n - o).abs() >= 1e-3)
            .unwrap_or(false);
        if di_changed {
            if let (Some(old_di), Some(new_di)) = (snap.old_di_mm, new_di) {
                let (c, f, d) = cascade_shell_diameter(
                    &snap.old_id,
                    old_di,
                    new_di,
                    snap.old_len_mm,
                    new_len,
                )?;
                cascaded.extend(c);
                cascade_failures.extend(f);
                deferred_ids.extend(d);
            }
        } else {
            if let (Some(ol), Some(nl)) = (snap.old_len_mm, new_len) {
                if (nl - ol).abs() >= 1e-3 {
                    let (c, f, d) = cascade_shell_length(&snap.old_id, ol, nl)?;
                    cascaded.extend(c);
                    cascade_failures.extend(f);
                    deferred_ids.extend(d);
                }
            }
            if let (Some(ot), Some(nt)) = (snap.old_thk_mm, new_thk) {
                if (nt - ot).abs() >= 1e-3 {
                    let (c, f, d) =
                        cascade_shell_thickness(&snap.old_id, ot, nt, &cascaded)?;
                    cascaded.extend(c);
                    cascade_failures.extend(f);
                    deferred_ids.extend(d);
                }
            }
        }
    } else if snap.old_kind == "nozzle_manhole" {
        let new_tag = clean_params
            .get("tag")
            .and_then(Value::as_str)
            .or(snap.old_tag.as_deref());
        let (c, f, d) = cascade_nozzle_dependents(
            snap.old_tag.as_deref(),
            new_tag,
            snap.old_parent_id.as_deref(),
        )?;
        cascaded.extend(c);
        cascade_failures.extend(f);
        deferred_ids.extend(d);
    }

    if snap.is_main || entry == "insert-shell" {
        shell_head::sync_layout(&json!({}))?;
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
        if !deferred_ids.is_empty() {
            obj.insert("deferred_cascade_ids".into(), json!(deferred_ids));
        }
        if let Some(ref old_c) = snap.old_component {
            obj.insert("replaced_component".into(), json!(old_c));
        }
    }
    sync_host_parameters_best_effort();
    Ok(reply)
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
                    "document.inspect" => Ok(json!({ "timeline": [{ "id": 77 }] })),
                    "component.list" => Ok(json!({
                        "components": [
                            { "name": "NOZZLE_N1" },
                            { "name": "SHELL_1" }
                        ]
                    })),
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
                    cad_ops::create_component("FIRST")?;
                    cad_ops::create_component("SECOND")?;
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
                    if command != "storage.get" {
                        log.borrow_mut().push((command.to_string(), args));
                    }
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
        // 1) 预检列表不包含旧组件时零次调用 component.delete，直接安全跳过
        let delete_called = Rc::new(RefCell::new(false));
        let skip_res = store::with_test_commands(
            {
                let delete_called = Rc::clone(&delete_called);
                move |command, _| match command {
                    "component.list" => Ok(json!({ "components": [{ "name": "OTHER" }] })),
                    "component.delete" => {
                        *delete_called.borrow_mut() = true;
                        Ok(Value::Null)
                    }
                    _ => panic!("未预期命令 {command}"),
                }
            },
            || delete_old_component_best_effort("SHELL_OLD"),
        );
        assert!(skip_res.is_ok());
        assert!(!*delete_called.borrow());

        // 2) 预检不可用时的错误信息兜底与真实内部错误传播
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

    #[test]
    fn delete_component_guards_children_and_cleans_opening_feature() {
        let mut doc = Document::default();
        let a = doc.assembly_mut();
        a.main_components.push(MainComponent {
            id: "shell_1".into(),
            kind: "shell".into(),
            component: "SHELL_1".into(),
            params: json!({ "diameter_mm": 1600.0, "length_mm": 3000.0 })
                .as_object()
                .cloned()
                .unwrap(),
            extra: Map::new(),
        });
        a.attachments.push(Attachment {
            id: "nozzle_1".into(),
            kind: "nozzle_manhole".into(),
            parent_id: Some("shell_1".into()),
            component: Some("NOZZLE_N1".into()),
            params: json!({ "opening": "cut", "opening_feature": 77 })
                .as_object()
                .cloned()
                .unwrap(),
            extra: Map::new(),
        });
        let stored = Rc::new(RefCell::new(json!(doc)));
        let deleted_comps = Rc::new(RefCell::new(Vec::<Value>::new()));
        let deleted_feats = Rc::new(RefCell::new(Vec::<Value>::new()));

        let res: Result<(), PluginError> = store::with_test_commands(
            {
                let stored = Rc::clone(&stored);
                let deleted_comps = Rc::clone(&deleted_comps);
                let deleted_feats = Rc::clone(&deleted_feats);
                move |command, args| match command {
                    "storage.get" => Ok(json!({ "document": *stored.borrow(), "format": 2 })),
                    "storage.set" => {
                        *stored.borrow_mut() = args["document"].clone();
                        Ok(Value::Null)
                    }
                    "document.inspect" => Ok(json!({ "timeline": [{ "id": 77 }] })),
                    "component.list" => Ok(json!({
                        "components": [
                            { "name": "NOZZLE_N1" },
                            { "name": "SHELL_1" }
                        ]
                    })),
                    "component.delete" => {
                        deleted_comps.borrow_mut().push(args["component"].clone());
                        Ok(Value::Null)
                    }
                    "selection.delete" => {
                        deleted_feats.borrow_mut().push(args["items"].clone());
                        Ok(Value::Null)
                    }
                    "parameters.change" | "parameters.add" => Ok(Value::Null),
                    _ => panic!("未预期命令 {command}"),
                }
            },
            || {
                // 1) 未勾选 cascade_attachments 时拒绝删除带挂靠件的主构件
                let blocked =
                    delete_component(&json!({ "id": "shell_1", "cascade_attachments": false }));
                assert!(matches!(blocked, Err(PluginError::InvalidInput(_))));

                // 2) 单独删除附属件时清理父壳体开孔特征与组件
                let del_att = delete_component(&json!({ "id": "nozzle_1" }))?;
                assert_eq!(del_att["deleted_kind"], json!("attachment"));
                assert_eq!(del_att["deleted_id"], json!("nozzle_1"));

                // 3) 此时删除主构件成功
                let del_main = delete_component(&json!({ "id": "shell_1" }))?;
                assert_eq!(del_main["deleted_kind"], json!("main"));
                Ok(())
            },
        );
        assert!(res.is_ok());
        assert_eq!(
            *deleted_feats.borrow(),
            vec![json!([{ "id": 77, "type": "feature" }])]
        );
        assert_eq!(
            *deleted_comps.borrow(),
            vec![json!("NOZZLE_N1"), json!("SHELL_1")]
        );
    }

    #[test]
    fn switch_orientation_rotates_and_updates_z_metadata_roundtrip() {
        let mut doc = Document::default();
        let a = doc.assembly_mut();
        a.orientation = "horizontal".into();
        a.main_components.push(MainComponent {
            id: "shell_1".into(),
            kind: "shell".into(),
            component: "SHELL_1".into(),
            params: json!({ "start_x_mm": 400.0 })
                .as_object()
                .cloned()
                .unwrap(),
            extra: Map::new(),
        });
        a.attachments.push(Attachment {
            id: "nozzle_1".into(),
            kind: "nozzle_manhole".into(),
            parent_id: Some("shell_1".into()),
            component: Some("NOZZLE_N1".into()),
            params: json!({ "abs_x_mm": 1200.0 })
                .as_object()
                .cloned()
                .unwrap(),
            extra: Map::new(),
        });
        let angles = Rc::new(RefCell::new(Vec::<f64>::new()));
        let res: Result<(), PluginError> = store::with_test_commands(
            {
                let angles = Rc::clone(&angles);
                move |command, args| match command {
                    "component.list" => Ok(json!({
                        "components": [
                            { "name": "SHELL_1", "bodies": ["B_SH"] },
                            { "name": "NOZZLE_N1", "bodies": ["B_NZ"] }
                        ]
                    })),
                    "component.activate" => Ok(Value::Null),
                    "solid.move" => {
                        angles.borrow_mut().push(args["angle"].as_f64().unwrap());
                        Ok(Value::Null)
                    }
                    _ => panic!("未预期命令 {command}"),
                }
            },
            || {
                let n1 = switch_orientation(&mut doc, "vertical")?;
                assert_eq!(n1, 2);
                assert_eq!(doc.assembly().unwrap().orientation, "vertical");
                assert_eq!(
                    doc.assembly().unwrap().main_components[0]
                        .params
                        .get("start_z_mm"),
                    Some(&json!(400.0))
                );
                assert_eq!(
                    doc.assembly().unwrap().attachments[0]
                        .params
                        .get("abs_z_mm"),
                    Some(&json!(1200.0))
                );

                let n2 = switch_orientation(&mut doc, "horizontal")?;
                assert_eq!(n2, 2);
                assert_eq!(doc.assembly().unwrap().orientation, "horizontal");
                assert!(doc.assembly().unwrap().main_components[0]
                    .params
                    .get("start_z_mm")
                    .is_none());
                assert!(doc.assembly().unwrap().attachments[0]
                    .params
                    .get("abs_z_mm")
                    .is_none());
                Ok(())
            },
        );
        assert!(res.is_ok());
        assert_eq!(*angles.borrow(), vec![-90.0, -90.0, 90.0, 90.0]);
    }

    #[test]
    fn reconcile_pending_and_dirty_skips_clean_and_recuts_pending_opening() {
        let mut doc = Document::default();
        let a = doc.assembly_mut();
        a.main_components.push(MainComponent {
            id: "shell_1".into(),
            kind: "shell".into(),
            component: "SHELL_1".into(),
            params: json!({
                "diameter_mm": 1600.0,
                "nominal_thickness_mm": 12.0,
                "length_mm": 4000.0,
                "start_x_mm": 0.0,
                "body": "SHELL_BODY_1"
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        a.attachments.push(Attachment {
            id: "nozzle_1".into(),
            kind: "nozzle_manhole".into(),
            parent_id: Some("shell_1".into()),
            component: Some("NOZZLE_N1".into()),
            params: json!({
                "dn": 100.0,
                "pipe_od_mm": 114.3,
                "angle_deg": 0.0,
                "axial_ref": "left_tl",
                "axial_pos_mm": 1000.0,
                "opening": "cut"
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        let stored = Rc::new(RefCell::new(json!(doc)));
        let writes = Rc::new(RefCell::new(0usize));

        // 1) 无 dirty / pending 时零写入快速返回
        let clean = store::with_test_commands(
            {
                let stored = Rc::clone(&stored);
                let writes = Rc::clone(&writes);
                move |command, _| match command {
                    "storage.get" => Ok(json!({ "document": *stored.borrow(), "format": 2 })),
                    "storage.set" => {
                        *writes.borrow_mut() += 1;
                        Ok(Value::Null)
                    }
                    _ => panic!("洁净态不应调用宿主命令 {command}"),
                }
            },
            reconcile_pending_and_dirty,
        )
        .unwrap();
        assert!(clean.0.is_empty() && clean.1.is_empty() && clean.2.is_empty());
        assert_eq!(*writes.borrow(), 0);

        // 2) 将管口标记为 opening=pending 后，reconcile_pending_and_dirty 自动补切并写回新 feature ID
        doc.assembly_mut().attachments[0]
            .params
            .insert("opening".into(), json!("pending"));
        *stored.borrow_mut() = json!(doc);

        let recut = store::with_test_commands(
            {
                let stored = Rc::clone(&stored);
                move |command, args| match command {
                    "storage.get" => Ok(json!({ "document": *stored.borrow(), "format": 2 })),
                    "storage.set" => {
                        *stored.borrow_mut() = args["document"].clone();
                        Ok(Value::Null)
                    }
                    "component.activate" => Ok(Value::Null),
                    "solid.cylinder" => Ok(json!({ "feature": 901 })),
                    _ => panic!("未预期命令 {command}"),
                }
            },
            reconcile_pending_and_dirty,
        )
        .unwrap();
        assert_eq!(recut.1, vec!["nozzle_1".to_string()]);
        assert!(recut.2.is_empty());
        let updated: Document = serde_json::from_value(stored.borrow().clone()).unwrap();
        let att = &updated.assembly().unwrap().attachments[0];
        assert_eq!(att.params.get("opening"), Some(&json!("cut")));
        assert_eq!(att.params.get("opening_feature"), Some(&json!(901)));
    }

    #[test]
    fn rotate_opening_args_maps_horizontal_x_to_vertical_z() {
        let mut nozzle_args = json!({
            "base": [1000.0, 612.0, 0.0],
            "axis": [0.0, 1.0, 0.0],
        });
        rotate_opening_args_to_vertical(&mut nozzle_args);
        assert_eq!(nozzle_args["base"], json!([-0.0, 612.0, 1000.0]));
        assert_eq!(nozzle_args["axis"], json!([-0.0, 1.0, 0.0]));

        let mut head_args = json!({
            "base": [554.0, 0.0, 0.0],
            "axis": [1.0, 0.0, 0.0],
        });
        rotate_opening_args_to_vertical(&mut head_args);
        assert_eq!(head_args["base"], json!([-0.0, 0.0, 554.0]));
        assert_eq!(head_args["axis"], json!([-0.0, 0.0, 1.0]));
    }

    #[test]
    fn delete_opening_feature_tolerates_missing_feature() {
        // 1) timeline 预检不包含目标特征时零次调用 selection.delete，直接安全跳过
        let delete_called = Rc::new(RefCell::new(false));
        let skip_res = store::with_test_commands(
            {
                let delete_called = Rc::clone(&delete_called);
                move |command, _| match command {
                    "document.inspect" => Ok(json!({ "timeline": [{ "id": 12 }] })),
                    "selection.delete" => {
                        *delete_called.borrow_mut() = true;
                        Ok(Value::Null)
                    }
                    _ => panic!("未预期命令 {command}"),
                }
            },
            || delete_opening_feature_best_effort(999_999),
        );
        assert!(skip_res.is_ok());
        assert!(!*delete_called.borrow());

        // 2) 预检不可用时的错误信息兜底与真实内部错误传播
        let ok_res = store::with_test_commands(
            |_, _| Err(invalid("items", "no feature 999999")),
            || delete_opening_feature_best_effort(999_999),
        );
        assert!(ok_res.is_ok());

        let err_res = store::with_test_commands(
            |_, _| Err(crate::error::failed("selection.delete", "host crash")),
            || delete_opening_feature_best_effort(999_999),
        );
        assert!(err_res.is_err());
    }

    #[test]
    fn dirty_head_uses_pending_diameter_instead_of_first_shell() {
        // 模拟变径容器：第一个筒节 shell_1 为 DN1200，大端封头带 pending_diameter_mm=2000，
        // 应优先使用 2000 而不是第一个筒节的 1200；不带时才回退到 1200。
        let mut with_pending = json!({
            "diameter_mm": 1600.0,
            "nominal_thickness_mm": 14.0,
            "direction": "+X",
            "dirty": true,
            "pending_diameter_mm": 2000.0,
            "body": "HEAD_OLD_Body",
            "component_name": "HEAD_OLD",
            "if_revision": 5,
        })
        .as_object()
        .cloned()
        .unwrap();
        prepare_dirty_head_params(&mut with_pending, Some(1200.0));
        assert_eq!(with_pending.get("diameter_mm"), Some(&json!(2000.0)));
        assert!(with_pending.get("pending_diameter_mm").is_none());
        assert!(with_pending.get("dirty").is_none());
        assert!(with_pending.get("body").is_none());
        assert!(with_pending.get("component_name").is_none());
        assert!(with_pending.get("if_revision").is_none());

        let mut without_pending = json!({
            "diameter_mm": 1000.0,
            "dirty": true,
            "body": "HEAD_OLD_Body",
        })
        .as_object()
        .cloned()
        .unwrap();
        prepare_dirty_head_params(&mut without_pending, Some(1200.0));
        assert_eq!(without_pending.get("diameter_mm"), Some(&json!(1200.0)));
        assert!(without_pending.get("dirty").is_none());
        assert!(without_pending.get("body").is_none());
    }

    #[test]
    fn cascade_tier_includes_lining_and_parse_mm_value_handles_units() {
        assert_eq!(cascade_tier("lining"), Some(3));
        assert_eq!(estimated_cascade_calls("lining"), 120);
        assert_eq!(parse_mm_value(&json!(150)), Some(150.0));
        assert_eq!(parse_mm_value(&json!("DN150")), Some(150.0));
        assert_eq!(parse_mm_value(&json!("1600.0 mm")), Some(1600.0));
        assert_eq!(parse_mm_value(&json!("1.6 m")), Some(1600.0));
        assert_eq!(parse_mm_value(&json!("160 cm")), Some(1600.0));
        assert_eq!(parse_mm_value(&json!("90°")), Some(90.0));
        assert_eq!(parse_mm_value(&json!("invalid")), None);
    }

    #[test]
    fn ui_value_labels_unwrap_for_inline_edits() {
        assert_eq!(parse_mm_value(&json!({ "number": 150 })), Some(150.0));
        assert_eq!(parse_mm_value(&json!({ "integer": 150 })), Some(150.0));
        assert_eq!(parse_mm_value(&json!({ "text": "DN150" })), Some(150.0));
        assert_eq!(parse_mm_value(&json!({ "text": "150 mm" })), Some(150.0));
        assert_eq!(parse_mm_value(&json!({ "flag": true })), None);
        assert_eq!(ui_text(&json!({ "text": " N9 " })), Some("N9".into()));
        assert_eq!(ui_text(&json!({ "number": 150 })), Some("150".into()));
        assert_eq!(ui_text(&json!({ "flag": true })), None);
        assert_eq!(ui_text(&json!({ "text": "   " })), Some(String::new()));
    }

    #[test]
    fn inline_axial_to_left_tl_converts_absolute_and_rejects_out_of_range() {
        assert_eq!(inline_axial_to_left_tl(1000.0, 500.0, 4000.0).unwrap(), 500.0);
        assert_eq!(inline_axial_to_left_tl(499.6, 500.0, 4000.0).unwrap(), 0.0);
        assert_eq!(inline_axial_to_left_tl(4500.4, 500.0, 4000.0).unwrap(), 4000.0);
        assert!(inline_axial_to_left_tl(449.0, 500.0, 4000.0).is_err());
        assert!(inline_axial_to_left_tl(4501.0, 500.0, 4000.0).is_err());
    }

    #[test]
    fn host_params_list_accepts_params_parameters_and_bare_array() {
        let item = json!({ "name": "PV_Di", "expression": "2400 mm", "value": 2400.0 });
        assert_eq!(
            host_params_list(&json!({ "params": [item.clone()] })),
            Some(vec![item.clone()])
        );
        assert_eq!(
            host_params_list(&json!({ "parameters": [item.clone()] })),
            Some(vec![item.clone()])
        );
        assert_eq!(
            host_params_list(&json!([item.clone()])),
            Some(vec![item.clone()])
        );
        assert_eq!(host_params_list(&json!({ "timeline": [] })), None);
    }

    #[test]
    fn plan_host_parameter_update_respects_diameter_basis() {
        let od = json!({
            "diameter_basis": "OD",
            "diameter_mm": 2428.0,
            "nominal_thickness_mm": 14.0,
            "length_mm": 4000.0,
        })
        .as_object()
        .cloned()
        .unwrap();
        assert_eq!(main_di_of(&od), Some(2400.0));
        assert!(plan_host_parameter_update(&od, Some(2400.0), Some(4000.0), Some(14.0), 1).is_none());

        let wider = plan_host_parameter_update(&od, Some(2500.0), Some(4000.0), Some(14.0), 1).unwrap();
        assert_eq!(wider.get("diameter_mm"), Some(&json!(2528.0)));
        assert_eq!(wider.get("nominal_thickness_mm"), Some(&json!(14.0)));

        let thicker = plan_host_parameter_update(&od, Some(2400.0), Some(4000.0), Some(16.0), 1).unwrap();
        assert_eq!(thicker.get("diameter_mm"), Some(&json!(2432.0)));
        assert_eq!(thicker.get("nominal_thickness_mm"), Some(&json!(16.0)));

        let longer = plan_host_parameter_update(&od, Some(2400.0), Some(4500.0), Some(14.0), 1).unwrap();
        assert_eq!(longer.get("length_mm"), Some(&json!(4500.0)));
        assert!(plan_host_parameter_update(&od, Some(2400.0), Some(4500.0), Some(14.0), 2).is_none());

        let id = json!({
            "diameter_basis": "ID",
            "diameter_mm": 2400.0,
            "nominal_thickness_mm": 14.0,
            "length_mm": 4000.0,
        })
        .as_object()
        .cloned()
        .unwrap();
        let id_wider = plan_host_parameter_update(&id, Some(2500.0), Some(4000.0), Some(14.0), 1).unwrap();
        assert_eq!(id_wider.get("diameter_mm"), Some(&json!(2500.0)));
        let id_thicker = plan_host_parameter_update(&id, Some(2400.0), Some(4000.0), Some(16.0), 1).unwrap();
        assert_eq!(id_thicker.get("diameter_mm"), Some(&json!(2400.0)));
        assert_eq!(id_thicker.get("nominal_thickness_mm"), Some(&json!(16.0)));

        let mut od_mut = od.clone();
        set_params_di(&mut od_mut, 2500.0);
        assert_eq!(od_mut.get("diameter_mm"), Some(&json!(2528.0)));
        let mut id_mut = id.clone();
        set_params_di(&mut id_mut, 2500.0);
        assert_eq!(id_mut.get("diameter_mm"), Some(&json!(2500.0)));
    }

    #[test]
    fn sync_host_parameters_best_effort_reads_params_and_uses_inner_diameter() {
        let mut doc = Document::default();
        doc.assembly_mut().main_components.push(MainComponent {
            id: "shell_1".into(),
            kind: "shell".into(),
            component: "SHELL_OD2428".into(),
            params: json!({
                "diameter_basis": "OD",
                "diameter_mm": 2428.0,
                "nominal_thickness_mm": 14.0,
                "length_mm": 4000.0,
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        let document = json!(doc);

        // 1) 宿主参数表已是内径 2400 mm：视为一致，不再发 parameters.change
        let calls = Rc::new(RefCell::new(Vec::<String>::new()));
        store::with_test_commands(
            {
                let document = document.clone();
                let calls = Rc::clone(&calls);
                move |command, _args| {
                    calls.borrow_mut().push(command.to_string());
                    match command {
                        "storage.get" => Ok(json!({ "document": document, "format": 2 })),
                        "document.inspect" => Ok(json!({
                            "params": [
                                { "name": "PV_Di", "expression": "2400.0 mm", "value": 2400.0 },
                                { "name": "PV_L", "expression": "4000.0 mm", "value": 4000.0 },
                                { "name": "PV_Tn", "expression": "14.0 mm", "value": 14.0 }
                            ]
                        })),
                        other => panic!("参数一致时不应调用 {other}"),
                    }
                }
            },
            sync_host_parameters_best_effort,
        );
        assert_eq!(*calls.borrow(), vec!["storage.get", "document.inspect"]);

        // 2) 宿主参数表被误写成外径 2428 mm：应按内径 2400 mm 纠正 PV_Di
        let writes = Rc::new(RefCell::new(Vec::<(String, Value)>::new()));
        store::with_test_commands(
            {
                let document = document.clone();
                let writes = Rc::clone(&writes);
                move |command, args| match command {
                    "storage.get" => Ok(json!({ "document": document, "format": 2 })),
                    "document.inspect" => Ok(json!({
                        "params": [
                            { "name": "PV_Di", "expression": "2428.0 mm", "value": 2428.0 },
                            { "name": "PV_L", "expression": "4000.0 mm", "value": 4000.0 },
                            { "name": "PV_Tn", "expression": "14.0 mm", "value": 14.0 }
                        ]
                    })),
                    "parameters.change" | "parameters.add" => {
                        writes.borrow_mut().push((command.to_string(), args));
                        Ok(Value::Null)
                    }
                    other => panic!("未预期命令 {other}"),
                }
            },
            sync_host_parameters_best_effort,
        );
        let writes = writes.borrow();
        assert_eq!(writes.len(), 1);
        assert_eq!(writes[0].0, "parameters.change");
        assert_eq!(writes[0].1["name"], json!("PV_Di"));
        assert_eq!(writes[0].1["expression"], json!("2400.0 mm"));
    }

    #[test]
    fn handle_nozzle_table_event_returns_edit_row_fields() {
        let mut doc = Document::default();
        doc.assembly_mut().main_components.push(MainComponent {
            id: "shell_1".into(),
            kind: "shell".into(),
            component: "SHELL_DN2400".into(),
            params: json!({
                "diameter_basis": "ID",
                "diameter_mm": 2400.0,
                "nominal_thickness_mm": 14.0,
                "length_mm": 4000.0,
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        doc.assembly_mut().attachments.push(Attachment {
            id: "nozzle_1".into(),
            kind: "nozzle_manhole".into(),
            parent_id: Some("shell_1".into()),
            component: Some("NOZZLE_N1".into()),
            params: json!({
                "tag": "N1",
                "dn": 100.0,
                "angle_deg": 90.0,
                "axial_ref": "left_tl",
                "axial_pos_mm": 1000.0,
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        let document = json!(doc);
        let reply = store::with_test_commands(
            move |command, _| match command {
                "storage.get" => Ok(json!({ "document": document, "format": 2 })),
                other => panic!("未预期命令 {other}"),
            },
            || {
                handle_nozzle_table_event(&json!({
                    "panel": "vessel",
                    "event": "edit",
                    "path": "/nozzles",
                    "row": "nozzle_1",
                    "value": null
                }))
            },
        )
        .unwrap()
        .unwrap();
        assert_eq!(reply["ok"], json!(true));
        assert_eq!(reply["action"], json!("edit_row"));
        assert_eq!(reply["row"], json!("nozzle_1"));
        assert_eq!(reply["entry"], json!("insert-nozzle"));
        assert_eq!(reply["fields"]["tag"], json!("N1"));
        assert_eq!(reply["fields"]["dn"], json!(100.0));
        assert_eq!(reply["fields"]["angle"], json!(90.0));
        assert_eq!(reply["fields"]["axial"], json!(1000.0));
    }
}
