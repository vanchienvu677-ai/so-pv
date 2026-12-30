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
use crate::topology;
use crate::store::{self, cmd};
use serde_json::{json, Map, Value};
use std::collections::HashMap;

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

/// 将卧式 `+X` 坐标系下的开孔圆柱参数（`base` 与 `axis`）绕 Y 轴旋转 `-90°` 映射至立式 `+Z` 坐标系：
/// `(x, y, z) -> (-z, y, x)`。
fn rotate_opening_args_to_vertical(args: &mut Value) {
    for key in ["base", "axis"] {
        if let Some(arr) = args.get_mut(key).and_then(Value::as_array_mut) {
            if arr.len() == 3 {
                if let (Some(x), Some(y), Some(z)) =
                    (arr[0].as_f64(), arr[1].as_f64(), arr[2].as_f64())
                {
                    arr[0] = json!(-z);
                    arr[1] = json!(y);
                    arr[2] = json!(x);
                }
            }
        }
    }
}

fn is_vertical_assembly() -> bool {
    store::with_document(|doc| {
        doc.and_then(|d| d.assembly())
            .map(|a| a.orientation.eq_ignore_ascii_case("vertical"))
            .unwrap_or(false)
    })
    .unwrap_or(false)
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

/// 级联单次快速命令的安全重建件数保险上限（job 入口放宽至 64 件，配合真实 `host_calls` 预算保护使用）。
const MAX_CASCADE_ITEMS_PER_RUN: usize = 10;
const MAX_CASCADE_ITEMS_JOB: usize = 64;

fn max_cascade_items() -> usize {
    if store::is_job_budget() {
        MAX_CASCADE_ITEMS_JOB
    } else {
        MAX_CASCADE_ITEMS_PER_RUN
    }
}

/// 估算单个构件级联重建所需宿主调用数，用于防止撞穿宿主调用预算硬上限。
fn estimated_cascade_calls(kind: &str) -> u32 {
    match kind {
        "lining" => 120,
        "saddle" => 95,
        "vertical_support" => 85,
        "tube_bundle" => 70,
        "nozzle_manhole" => 55,
        "vessel_flange" => 35,
        "elliptical_head" | "dished_head" | "spherical_head" | "flat_head" => 25,
        _ => 30,
    }
}

/// 检查当前剩余宿主调用预算是否足够重建下一件构件并保留收尾余量（自动识别 fast / job 预算）。
fn has_cascade_budget(est_calls: u32) -> bool {
    store::host_calls_used() + est_calls + store::HOST_CALL_RESERVE
        <= store::effective_host_call_limit()
}

/// `reconcile_pending_and_dirty` 返回值：`(已补算构件 ID, 已补切开孔 ID, 失败详情)`。
pub type ReconcilePendingResult = (Vec<String>, Vec<String>, Vec<Value>);

/// 级联更新返回值：`(已级联构件 ID, 失败详情, 延迟补算构件 ID)`。
type CascadeResult = (Vec<String>, Vec<Value>, Vec<String>);

struct DirtyAttachment {
    tier: u8,
    id: String,
    kind: String,
    parent_id: Option<String>,
    params: Map<String, Value>,
}

fn cascade_tier(kind: &str) -> Option<u8> {
    match kind {
        "saddle" | "vertical_support" | "vessel_flange" | "stiffener_ring" | "tube_bundle"
        | "heating_coil" => Some(1),
        "nozzle_manhole" => Some(2),
        "repad" | "lining" | "platform" | "ladder" | "lifting_lug" | "nameplate"
        | "earthing_lug" | "sight_glass" | "level_gauge" | "safety_valve" | "rupture_disc"
        | "breather_valve" | "flame_arrestor" | "elbow" | "tee" | "reducer" | "pipe_cap"
        | "spectacle_blind" | "steel_beam" | "demister" | "impingement_plate"
        | "vortex_breaker" | "packing_support" | "insulation_ring" | "tray_support_ring"
        | "liquid_distributor" | "liquid_collector" => Some(3),
        _ => None,
    }
}

fn mark_deferred_dirty(deferred: &[String], pending_di: Option<f64>) {
    if deferred.is_empty() {
        return;
    }
    if let Ok(mut d) = store::open(None) {
        let asm = d.assembly_mut();
        for did in deferred {
            if let Some(mc) = asm.main_components.iter_mut().find(|c| c.id == *did) {
                mc.params.insert("dirty".into(), json!(true));
                if let Some(di) = pending_di {
                    mc.params.insert("pending_diameter_mm".into(), json!(di));
                }
            } else if let Some(att) = asm.attachments.iter_mut().find(|t| t.id == *did) {
                att.params.insert("dirty".into(), json!(true));
                if att.params.get("opening").and_then(Value::as_str) == Some("cut") {
                    att.params.insert("opening".into(), json!("pending"));
                }
            }
        }
        let _ = store::save(&mut d);
    }
}

/// 当筒节直径变化时，按拓扑层级（封头 → 支座/法兰/加强圈/管束/盘管 → 管口/人孔 → 补强圈/内衬/内件/附件）
/// 级联重建全部径向挂靠件；超出单次宿主调用预算的构件标记 `dirty: true`（或 `opening: "pending"`）交由后续补算。
fn cascade_shell_diameter(
    shell_id: &str,
    old_di: f64,
    new_di: f64,
    old_len: Option<f64>,
    new_len: Option<f64>,
) -> Result<CascadeResult, PluginError> {
    if (new_di - old_di).abs() < 1e-3 {
        return Ok((Vec::new(), Vec::new(), Vec::new()));
    }
    let Some((matching_heads, mut matching_atts)) = store::with_document(|doc| {
        let a = doc?.assembly()?;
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
        // 2) 全部径向挂靠在该筒节上的附属件（含防腐衬里）按层级顺序级联重建
        let matching_atts: Vec<DirtyAttachment> = a
            .attachments
            .iter()
            .filter_map(|t| {
                if t.parent_id.as_deref() != Some(shell_id) {
                    return None;
                }
                let tier = cascade_tier(&t.kind)?;
                Some(DirtyAttachment {
                    tier,
                    id: t.id.clone(),
                    kind: t.kind.clone(),
                    parent_id: t.parent_id.clone(),
                    params: t.params.clone(),
                })
            })
            .collect();
        Some((matching_heads, matching_atts))
    })
    .ok()
    .flatten() else {
        return Ok((Vec::new(), Vec::new(), Vec::new()));
    };
    matching_atts.sort_by_key(|att| att.tier);

    let mut cascaded = Vec::new();
    let mut failures = Vec::new();
    let mut deferred = Vec::new();
    let mut budget_used = 0usize;
    let max_items = max_cascade_items();

    for (hid, hkind, mut hparams) in matching_heads {
        let est = estimated_cascade_calls(&hkind);
        if budget_used >= max_items || !has_cascade_budget(est) {
            deferred.push(hid);
            continue;
        }
        budget_used += 1;
        set_params_di(&mut hparams, new_di);
        hparams.remove("body");
        hparams.remove("component_name");
        hparams.remove("if_revision");
        hparams.remove("dirty");
        hparams.remove("pending_diameter_mm");
        let req = Value::Object(hparams);
        let res = match hkind.as_str() {
            "elliptical_head" => run_cascade_edit(&hid, || shell_head::insert_head(&req)),
            "dished_head" => run_cascade_edit(&hid, || shell_head::insert_dished_head(&req)),
            "spherical_head" => run_cascade_edit(&hid, || shell_head::insert_spherical_head(&req)),
            "flat_head" => run_cascade_edit(&hid, || shell_head::insert_flat_head(&req)),
            _ => continue,
        };
        match res? {
            Ok(_) => cascaded.push(hid),
            Err(error) => failures.push(json!({ "id": hid, "error": format!("{error:?}") })),
        }
    }

    let len_changed = old_len
        .zip(new_len)
        .map(|(ol, nl)| (nl - ol).abs() >= 1e-3)
        .unwrap_or(false);
    for mut att in matching_atts {
        let est = estimated_cascade_calls(&att.kind);
        if budget_used >= max_items || !has_cascade_budget(est) {
            deferred.push(att.id);
            continue;
        }
        budget_used += 1;
        if len_changed && att.kind == "lining" {
            if let Some(ol) = old_len {
                let was_full_len = att
                    .params
                    .get("lining_length_mm")
                    .and_then(Value::as_f64)
                    .map(|ll| (ll - ol).abs() <= 5.0)
                    .unwrap_or(false);
                if was_full_len {
                    att.params.remove("lining_length_mm");
                }
            }
        }
        match rebuild_attachment_for_shell(shell_id, new_di, &att.id, &att.kind, att.params)? {
            Ok(_) => cascaded.push(att.id),
            Err(error) => failures.push(json!({ "id": att.id, "error": format!("{error:?}") })),
        }
    }

    mark_deferred_dirty(&deferred, Some(new_di));
    Ok((cascaded, failures, deferred))
}

/// 当筒节长度变化时，级联重建所有以右/上切线（`right_tl`）定位的附属件以及整段跨距件（内衬/管束/盘管）。
fn cascade_shell_length(
    shell_id: &str,
    old_len: f64,
    new_len: f64,
) -> Result<CascadeResult, PluginError> {
    if (new_len - old_len).abs() < 1e-3 {
        return Ok((Vec::new(), Vec::new(), Vec::new()));
    }
    let Some((shell_di, mut targets)) = store::with_document(|doc| {
        let a = doc?.assembly()?;
        let shell_di = a
            .main_components
            .iter()
            .find(|c| c.id == shell_id)
            .and_then(|c| main_di_of(&c.params))
            .unwrap_or(1000.0);
        let targets: Vec<DirtyAttachment> = a
            .attachments
            .iter()
            .filter_map(|t| {
                if t.parent_id.as_deref() != Some(shell_id) {
                    return None;
                }
                let is_right_ref = t
                    .params
                    .get("axial_ref")
                    .or_else(|| t.params.get("ref_end"))
                    .and_then(Value::as_str)
                    == Some("right_tl");
                let is_span_kind = matches!(t.kind.as_str(), "lining" | "tube_bundle" | "heating_coil");
                if !is_right_ref && !is_span_kind {
                    return None;
                }
                let tier = cascade_tier(&t.kind)?;
                Some(DirtyAttachment {
                    tier,
                    id: t.id.clone(),
                    kind: t.kind.clone(),
                    parent_id: t.parent_id.clone(),
                    params: t.params.clone(),
                })
            })
            .collect();
        Some((shell_di, targets))
    })
    .ok()
    .flatten() else {
        return Ok((Vec::new(), Vec::new(), Vec::new()));
    };
    targets.sort_by_key(|att| att.tier);

    let mut cascaded = Vec::new();
    let mut failures = Vec::new();
    let mut deferred = Vec::new();
    let mut budget_used = 0usize;
    let max_items = max_cascade_items();

    for mut att in targets {
        let est = estimated_cascade_calls(&att.kind);
        if budget_used >= max_items || !has_cascade_budget(est) {
            deferred.push(att.id);
            continue;
        }
        budget_used += 1;
        if att.kind == "lining" {
            let was_full_len = att
                .params
                .get("lining_length_mm")
                .and_then(Value::as_f64)
                .map(|ll| (ll - old_len).abs() <= 5.0)
                .unwrap_or(false);
            if was_full_len {
                att.params.remove("lining_length_mm");
            }
        }
        match rebuild_attachment_for_shell(shell_id, shell_di, &att.id, &att.kind, att.params)? {
            Ok(_) => cascaded.push(att.id),
            Err(error) => failures.push(json!({ "id": att.id, "error": format!("{error:?}") })),
        }
    }

    mark_deferred_dirty(&deferred, None);
    Ok((cascaded, failures, deferred))
}

/// 当筒节壁厚变化时，级联重建依赖筒体外径（Di+2δ）或开孔深度的挂靠件。
fn cascade_shell_thickness(
    shell_id: &str,
    old_thk: f64,
    new_thk: f64,
    skip_ids: &[String],
) -> Result<CascadeResult, PluginError> {
    if (new_thk - old_thk).abs() < 1e-3 {
        return Ok((Vec::new(), Vec::new(), Vec::new()));
    }
    let Some((shell_di, mut targets)) = store::with_document(|doc| {
        let a = doc?.assembly()?;
        let shell_di = a
            .main_components
            .iter()
            .find(|c| c.id == shell_id)
            .and_then(|c| main_di_of(&c.params))
            .unwrap_or(1000.0);
        let targets: Vec<DirtyAttachment> = a
            .attachments
            .iter()
            .filter_map(|t| {
                if t.parent_id.as_deref() != Some(shell_id) || skip_ids.iter().any(|s| s == &t.id) {
                    return None;
                }
                if !matches!(
                    t.kind.as_str(),
                    "saddle"
                        | "vertical_support"
                        | "nozzle_manhole"
                        | "repad"
                        | "stiffener_ring"
                        | "lining"
                ) {
                    return None;
                }
                let tier = cascade_tier(&t.kind)?;
                Some(DirtyAttachment {
                    tier,
                    id: t.id.clone(),
                    kind: t.kind.clone(),
                    parent_id: t.parent_id.clone(),
                    params: t.params.clone(),
                })
            })
            .collect();
        Some((shell_di, targets))
    })
    .ok()
    .flatten() else {
        return Ok((Vec::new(), Vec::new(), Vec::new()));
    };
    targets.sort_by_key(|att| att.tier);

    let mut cascaded = Vec::new();
    let mut failures = Vec::new();
    let mut deferred = Vec::new();
    let mut budget_used = 0usize;
    let max_items = max_cascade_items();

    for att in targets {
        let est = estimated_cascade_calls(&att.kind);
        if budget_used >= max_items || !has_cascade_budget(est) {
            deferred.push(att.id);
            continue;
        }
        budget_used += 1;
        match rebuild_attachment_for_shell(shell_id, shell_di, &att.id, &att.kind, att.params)? {
            Ok(_) => cascaded.push(att.id),
            Err(error) => failures.push(json!({ "id": att.id, "error": format!("{error:?}") })),
        }
    }

    mark_deferred_dirty(&deferred, None);
    Ok((cascaded, failures, deferred))
}

/// 当管口/人孔被原位修改时，二次级联更新绑定的补强圈（repad）与带管口翻边的防腐内衬（lining）。
fn cascade_nozzle_dependents(
    old_tag: Option<&str>,
    new_tag: Option<&str>,
    parent_id: Option<&str>,
) -> Result<CascadeResult, PluginError> {
    let Some((mut targets, parent_di_by_id)) = store::with_document(|doc| {
        let a = doc?.assembly()?;
        let mut targets: Vec<DirtyAttachment> = Vec::new();
        for t in &a.attachments {
            if t.kind == "repad" {
                let bound_tag = t.params.get("nozzle_tag").and_then(Value::as_str);
                let matches_tag = match bound_tag {
                    Some(bt) if !bt.is_empty() => {
                        old_tag.map(|ot| bt.eq_ignore_ascii_case(ot)).unwrap_or(false)
                            || new_tag.map(|nt| bt.eq_ignore_ascii_case(nt)).unwrap_or(false)
                    }
                    _ => false,
                };
                if matches_tag {
                    let mut params = t.params.clone();
                    if let Some(nt) = new_tag.filter(|s| !s.is_empty()) {
                        params.insert("nozzle_tag".into(), json!(nt));
                    }
                    targets.push(DirtyAttachment {
                        tier: 1,
                        id: t.id.clone(),
                        kind: t.kind.clone(),
                        parent_id: t.parent_id.clone(),
                        params,
                    });
                }
            } else if t.kind == "lining"
                && t.params.get("cover_nozzles").and_then(Value::as_bool) != Some(false)
            {
                let same_parent = parent_id.is_none()
                    || t.parent_id.as_deref() == parent_id
                    || t.params.get("cover_heads").and_then(Value::as_bool) != Some(false);
                if same_parent {
                    targets.push(DirtyAttachment {
                        tier: 2,
                        id: t.id.clone(),
                        kind: t.kind.clone(),
                        parent_id: t.parent_id.clone(),
                        params: t.params.clone(),
                    });
                }
            }
        }
        let parent_di_by_id: HashMap<String, f64> = a
            .main_components
            .iter()
            .filter_map(|c| main_di_of(&c.params).map(|d| (c.id.clone(), d)))
            .collect();
        Some((targets, parent_di_by_id))
    })
    .ok()
    .flatten() else {
        return Ok((Vec::new(), Vec::new(), Vec::new()));
    };
    targets.sort_by_key(|att| att.tier);

    let mut cascaded = Vec::new();
    let mut failures = Vec::new();
    let mut deferred = Vec::new();
    let mut budget_used = 0usize;
    let max_items = max_cascade_items();

    for att in targets {
        let Some(pid) = att.parent_id.as_deref().filter(|s| !s.is_empty()) else {
            continue;
        };
        let p_di = parent_di_by_id.get(pid).copied().unwrap_or(1000.0);
        let est = estimated_cascade_calls(&att.kind);
        if budget_used >= max_items || !has_cascade_budget(est) {
            deferred.push(att.id);
            continue;
        }
        budget_used += 1;
        match rebuild_attachment_for_shell(pid, p_di, &att.id, &att.kind, att.params)? {
            Ok(_) => cascaded.push(att.id),
            Err(error) => failures.push(json!({ "id": att.id, "error": format!("{error:?}") })),
        }
    }

    mark_deferred_dirty(&deferred, None);
    Ok((cascaded, failures, deferred))
}

/// 按当前父筒节直径原位重建单个挂靠附属件（供级联更新与 `pv-sync` 补算复用）。
fn rebuild_attachment_for_shell(
    shell_id: &str,
    new_di: f64,
    aid: &str,
    akind: &str,
    mut aparams: Map<String, Value>,
) -> Result<Result<(EditSnapshot, Value), PluginError>, PluginError> {
    aparams.insert("parent_id".into(), json!(shell_id));
    aparams.remove("body");
    aparams.remove("component_name");
    aparams.remove("if_revision");
    aparams.remove("opening_feature");
    aparams.remove("dirty");
    aparams.insert("pair_symmetric".into(), json!(false));

    let is_manhole = aparams.get("is_manhole").and_then(Value::as_bool) == Some(true);
    if akind == "nozzle_manhole" {
        let was_cut = matches!(
            aparams.get("opening").and_then(Value::as_str),
            Some("cut") | Some("pending")
        );
        aparams.insert("cut_opening".into(), json!(was_cut));
        aparams.remove("opening");
    } else if akind == "vessel_flange" {
        aparams.insert("dn".into(), json!(new_di));
    } else if akind == "saddle" {
        if aparams.get("representation").and_then(|v| v.as_str()) == Some("standard_nb_t_47065_1") {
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
        akind,
        "demister" | "packing_support" | "liquid_distributor" | "liquid_collector"
    ) {
        aparams.insert("diameter_mm".into(), json!(new_di));
    }

    let req = Value::Object(aparams);
    match akind {
        "saddle" => run_cascade_edit(aid, || saddle::insert(&req)),
        "vertical_support" => run_cascade_edit(aid, || vertical_support::insert(&req)),
        "vessel_flange" => run_cascade_edit(aid, || vessel_flange::insert(&req)),
        "stiffener_ring" => run_cascade_edit(aid, || stiffener::insert(&req)),
        "tube_bundle" => run_cascade_edit(aid, || tube_bundle::insert(&req)),
        "heating_coil" => run_cascade_edit(aid, || coil::insert(&req)),
        "nozzle_manhole" if is_manhole => run_cascade_edit(aid, || manhole::insert(&req)),
        "nozzle_manhole" => run_cascade_edit(aid, || nozzle::insert_nozzle(&req)),
        "repad" => run_cascade_edit(aid, || repad::insert(&req)),
        "platform" | "ladder" | "lifting_lug" | "nameplate" | "earthing_lug" | "sight_glass"
        | "level_gauge" | "safety_valve" | "rupture_disc" | "breather_valve" | "flame_arrestor"
        | "elbow" | "tee" | "reducer" | "pipe_cap" | "spectacle_blind" | "steel_beam" => {
            run_cascade_edit(aid, || accessory::insert(&req))
        }
        _ => run_cascade_edit(aid, || internal::insert(&req)),
    }
}

/// 整理延迟补算封头的参数：优先采纳 `pending_diameter_mm`，缺失时才回退 `default_shell_di`，
/// 并清理 `dirty` 与旧实体引用字段。
fn prepare_dirty_head_params(hparams: &mut Map<String, Value>, default_shell_di: Option<f64>) {
    hparams.remove("dirty");
    let target_di = hparams
        .remove("pending_diameter_mm")
        .and_then(|v| v.as_f64())
        .or(default_shell_di);
    if let Some(di) = target_di {
        set_params_di(hparams, di);
    }
    hparams.remove("body");
    hparams.remove("component_name");
    hparams.remove("if_revision");
}

/// 在 `pv-sync`（长时 job 预算）中自动补算此前因预算限流标记为 `dirty: true` 的构件与 `opening: "pending"` 的开孔。
/// 若文档中没有任何待补项，零写入直接返回，不递增 `data_revision`。
pub fn reconcile_pending_and_dirty() -> Result<ReconcilePendingResult, PluginError> {
    let Some((dirty_heads, dirty_atts, pending_by_parent, default_shell_di, main_di_by_id, is_vert)) =
        store::with_document(|doc| {
            let a = doc?.assembly()?;

            let dirty_heads: Vec<(String, String, Map<String, Value>)> = a
                .main_components
                .iter()
                .filter(|c| {
                    is_head_kind(&c.kind)
                        && c.params.get("dirty").and_then(Value::as_bool) == Some(true)
                })
                .map(|c| (c.id.clone(), c.kind.clone(), c.params.clone()))
                .collect();

            let mut dirty_atts: Vec<DirtyAttachment> = a
                .attachments
                .iter()
                .filter(|t| t.params.get("dirty").and_then(Value::as_bool) == Some(true))
                .map(|t| DirtyAttachment {
                    tier: cascade_tier(&t.kind).unwrap_or(9),
                    id: t.id.clone(),
                    kind: t.kind.clone(),
                    parent_id: t.parent_id.clone(),
                    params: t.params.clone(),
                })
                .collect();
            dirty_atts.sort_by_key(|att| att.tier);

            // 保持原有按附属件出现顺序分组，同时用索引表做到 O(P) 归并。
            let mut pending_by_parent: Vec<(String, Vec<CutChildSpec>)> = Vec::new();
            let mut pending_index: HashMap<String, usize> = HashMap::new();
            for t in &a.attachments {
                let is_dirty = t.params.get("dirty").and_then(Value::as_bool) == Some(true);
                let is_pending = t.params.get("opening").and_then(Value::as_str) == Some("pending");
                if !is_dirty && is_pending {
                    if let Some(pid) = t.parent_id.as_deref().filter(|s| !s.is_empty()) {
                        let spec = CutChildSpec {
                            att_id: t.id.clone(),
                            params: t.params.clone(),
                        };
                        if let Some(&idx) = pending_index.get(pid) {
                            pending_by_parent[idx].1.push(spec);
                        } else {
                            pending_index.insert(pid.to_string(), pending_by_parent.len());
                            pending_by_parent.push((pid.to_string(), vec![spec]));
                        }
                    }
                }
            }

            let default_shell_di = a
                .main_components
                .iter()
                .find(|c| c.kind == "shell")
                .and_then(|c| main_di_of(&c.params));
            let main_di_by_id: HashMap<String, f64> = a
                .main_components
                .iter()
                .filter_map(|c| main_di_of(&c.params).map(|d| (c.id.clone(), d)))
                .collect();
            let is_vert = a.orientation.eq_ignore_ascii_case("vertical");
            Some((
                dirty_heads,
                dirty_atts,
                pending_by_parent,
                default_shell_di,
                main_di_by_id,
                is_vert,
            ))
        })
        .ok()
        .flatten()
    else {
        return Ok((Vec::new(), Vec::new(), Vec::new()));
    };

    if dirty_heads.is_empty() && dirty_atts.is_empty() && pending_by_parent.is_empty() {
        return Ok((Vec::new(), Vec::new(), Vec::new()));
    }

    let mut reconciled_dirty = Vec::new();
    let mut reapplied_openings = Vec::new();
    let mut failures = Vec::new();

    for (hid, hkind, mut hparams) in dirty_heads {
        prepare_dirty_head_params(&mut hparams, default_shell_di);
        let req = Value::Object(hparams);
        let res = match hkind.as_str() {
            "elliptical_head" => run_cascade_edit(&hid, || shell_head::insert_head(&req)),
            "dished_head" => run_cascade_edit(&hid, || shell_head::insert_dished_head(&req)),
            "spherical_head" => run_cascade_edit(&hid, || shell_head::insert_spherical_head(&req)),
            "flat_head" => run_cascade_edit(&hid, || shell_head::insert_flat_head(&req)),
            _ => continue,
        };
        match res? {
            Ok(_) => reconciled_dirty.push(hid),
            Err(error) => failures.push(json!({ "id": hid, "error": format!("{error:?}") })),
        }
    }

    for att in dirty_atts {
        let pid = att.parent_id.as_deref().unwrap_or_default();
        let parent_di = main_di_by_id.get(pid).copied().or(default_shell_di);
        let (Some(di), true) = (parent_di, !pid.is_empty()) else {
            if let Ok(mut d) = store::open(None) {
                if let Some(target) = d
                    .assembly_mut()
                    .attachments
                    .iter_mut()
                    .find(|t| t.id == att.id)
                {
                    target.params.remove("dirty");
                    let _ = store::save(&mut d);
                }
            }
            continue;
        };
        match rebuild_attachment_for_shell(pid, di, &att.id, &att.kind, att.params)? {
            Ok(_) => reconciled_dirty.push(att.id),
            Err(error) => failures.push(json!({ "id": att.id, "error": format!("{error:?}") })),
        }
    }

    for (pid, specs) in pending_by_parent {
        match reapply_parent_openings(&pid, &specs, is_vert) {
            Ok((ok_ids, mut op_fail)) => {
                reapplied_openings.extend(ok_ids);
                failures.append(&mut op_fail);
            }
            Err(error) => failures.push(json!({ "id": pid, "error": format!("{error:?}") })),
        }
    }

    Ok((reconciled_dirty, reapplied_openings, failures))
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

/// 删除原位编辑或移除附属件时留在父壳体上的布尔开孔特征；
/// 在 SolidCraft 宿主中对不存在的特征调用 `selection.delete` 会直接中止整次入口，
/// 因此先通过只读 `document.inspect(timeline=true)` 预检特征是否存在，不存在则记录警告并跳过。
fn delete_opening_feature_best_effort(feature: u64) -> Result<(), PluginError> {
    if let Ok(inspect) = cmd(
        "document.inspect",
        json!({ "bodies": false, "timeline": true, "sketch_counts": false }),
    ) {
        if let Some(timeline) = inspect.get("timeline").and_then(Value::as_array) {
            let exists = timeline
                .iter()
                .any(|item| item.get("id").and_then(Value::as_u64) == Some(feature));
            if !exists {
                #[cfg(not(test))]
                crate::craft::plugin::log::log(
                    crate::craft::plugin::log::Level::Warn,
                    &format!("父壳体开孔特征 {feature} 已不存在，跳过删除"),
                );
                return Ok(());
            }
        }
    }
    match cmd(
        "selection.delete",
        json!({ "items": [{ "id": feature, "type": "feature" }] }),
    ) {
        Ok(_) => Ok(()),
        Err(err) => {
            let msg = format!("{err:?}");
            let missing = msg.contains("no feature")
                || msg.contains("not found")
                || msg.contains("不存在");
            if missing {
                #[cfg(not(test))]
                crate::craft::plugin::log::log(
                    crate::craft::plugin::log::Level::Warn,
                    &format!("父壳体开孔特征 {feature} 已不存在，跳过删除：{msg}"),
                );
                Ok(())
            } else {
                Err(err)
            }
        }
    }
}

/// 删除原位编辑前的旧组件；先通过只读 `component.list` 预检组件是否存在，
/// 若用户已在模型中手动删改过该组件，则记录警告并跳过删除，避免宿主中止整次修复重建。
fn delete_old_component_best_effort(name: &str) -> Result<(), PluginError> {
    if let Ok(list) = cmd(
        "component.list",
        json!({ "compact": true, "bodies": false }),
    ) {
        if let Some(comps) = list.get("components").and_then(Value::as_array) {
            let exists = comps
                .iter()
                .any(|item| item.get("name").and_then(Value::as_str) == Some(name));
            if !exists {
                #[cfg(not(test))]
                crate::craft::plugin::log::log(
                    crate::craft::plugin::log::Level::Warn,
                    &format!("原位编辑旧组件 {name} 已不存在，跳过删除"),
                );
                return Ok(());
            }
        }
    }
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
    // 级联重建封头与附件时自动保留封头上的真实开孔。
    cad_ops::try_with_rollback(|| run_in_place_edit(edit_id, None, true, builder))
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
                    if att.parent_id.is_some() && att.params.get("axial_pos_mm").is_some() {
                        att.params.insert("elevation_auto".into(), json!(true));
                    }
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

/// 将指定组件列表（或兜底单实体）绕 Y 轴旋转 `angle_deg`（立式为 `-90°`，卧式恢复为 `+90°`）。
fn rotate_components_by_y(comp_names: &[String], fallback_body: Option<&str>, angle_deg: f64) -> Result<bool, PluginError> {
    let mut rotated_any = false;
    if !comp_names.is_empty() {
        if let Ok(list) = cmd("component.list", json!({ "compact": true, "bodies": true })) {
            if let Some(arr) = list.get("components").and_then(Value::as_array) {
                for cname in comp_names {
                    if let Some(bodies) = arr
                        .iter()
                        .find(|item| item.get("name").and_then(Value::as_str) == Some(cname))
                        .and_then(|item| item.get("bodies").and_then(Value::as_array))
                    {
                        let brefs: Vec<&str> = bodies.iter().filter_map(Value::as_str).collect();
                        if !brefs.is_empty() {
                            let _ = cmd("component.activate", json!({ "component": cname }));
                            if (angle_deg + 90.0).abs() < 1e-6 {
                                cad_ops::rotate_vertical_bodies(&brefs)?;
                            } else {
                                cmd(
                                    "solid.move",
                                    json!({
                                        "bodies": brefs,
                                        "origin": [0.0, 0.0, 0.0],
                                        "axis": [0.0, 1.0, 0.0],
                                        "angle": angle_deg,
                                    }),
                                )?;
                            }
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
        if let Some(body) = fallback_body.filter(|s| !s.is_empty()) {
            if let Some(cname) = comp_names.first() {
                let _ = cmd("component.activate", json!({ "component": cname }));
            }
            if (angle_deg + 90.0).abs() < 1e-6 {
                cad_ops::rotate_vertical_bodies(&[body])?;
            } else {
                cmd(
                    "solid.move",
                    json!({
                        "bodies": [body],
                        "origin": [0.0, 0.0, 0.0],
                        "axis": [0.0, 1.0, 0.0],
                        "angle": angle_deg,
                    }),
                )?;
            }
            if !comp_names.is_empty() {
                let _ = cmd("component.activate", json!({ "component": 0 }));
            }
            rotated_any = true;
        }
    }
    Ok(rotated_any)
}

/// 供批量管口等入口复用的立式姿态旋转辅助函数（+X → +Z，绕 Y 轴 -90°）。
pub fn rotate_components_to_vertical(
    comp_names: &[String],
    fallback_body: Option<&str>,
) -> Result<bool, PluginError> {
    rotate_components_by_y(comp_names, fallback_body, -90.0)
}

/// 整机卧式 ↔ 立式安全切换：统一旋转全部受管几何实体，并同步更新元数据标高字段。
pub fn switch_orientation(doc: &mut Document, target: &str) -> Result<usize, PluginError> {
    let current = doc
        .assembly()
        .map(|a| a.orientation.clone())
        .unwrap_or_else(|| "horizontal".into());
    if current.eq_ignore_ascii_case(target) {
        return Ok(0);
    }
    let to_vert = target.eq_ignore_ascii_case("vertical");
    let angle = if to_vert { -90.0 } else { 90.0 };

    let mut comp_names: Vec<String> = Vec::new();
    if let Some(a) = doc.assembly() {
        for mc in &a.main_components {
            if !mc.component.is_empty() && !comp_names.contains(&mc.component) {
                comp_names.push(mc.component.clone());
            }
        }
        for att in &a.attachments {
            if let Some(comp) = att.component.as_deref().filter(|s| !s.is_empty()) {
                if !comp_names.iter().any(|s| s == comp) {
                    comp_names.push(comp.to_string());
                }
            }
        }
    }
    if !comp_names.is_empty() {
        rotate_components_by_y(&comp_names, None, angle)?;
    }

    let a = doc.assembly_mut();
    a.orientation = if to_vert {
        "vertical".into()
    } else {
        "horizontal".into()
    };
    if to_vert {
        sync_vertical_z_metadata(doc);
    } else {
        for mc in &mut a.main_components {
            mc.params.remove("start_z_mm");
        }
        for att in &mut a.attachments {
            att.params.remove("abs_z_mm");
            att.params.remove("elevation_mm");
            att.params.remove("elevation_datum");
            att.params.remove("elevation_auto");
        }
    }
    Ok(comp_names.len())
}

/// 安全删除单个受管主构件或附属件（`pv-delete`）：
/// - 附属件：删除其 CAD 组件、父壳体开孔特征与关联焊缝；
/// - 主构件：若有挂靠附属件，需显式传入 `cascade_attachments: true` 才会级联删除，删后自动重排剩余串联布局。
pub fn delete_component(params: &Value) -> Result<Value, PluginError> {
    let id = params
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| invalid("id", "请填写要删除的构件 ID（可在结构树点击查看）"))?;
    let cascade = params
        .get("cascade_attachments")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let if_revision = params
        .get("if_revision")
        .filter(|v| !v.is_null())
        .map(|v| {
            v.as_u64()
                .ok_or_else(|| invalid("if_revision", "数据修订号应为非负整数"))
        })
        .transpose()?;

    let mut doc = store::open(if_revision)?;
    let a = doc.assembly_mut();

    if let Some(pos) = a.main_components.iter().position(|c| c.id == id) {
        let child_ids: Vec<String> = a
            .attachments
            .iter()
            .filter(|t| t.parent_id.as_deref() == Some(id))
            .map(|t| t.id.clone())
            .collect();
        if !child_ids.is_empty() && !cascade {
            return Err(invalid(
                "cascade_attachments",
                format!(
                    "主构件 {id} 下挂靠了 {} 件附属件（{}），请勾选 cascade_attachments=true 级联删除，或先删除附属件",
                    child_ids.len(),
                    child_ids.join("、")
                ),
            ));
        }
        let old_main = a.main_components.remove(pos);
        let mut deleted_comps = Vec::new();
        if !old_main.component.is_empty() {
            deleted_comps.push(old_main.component.clone());
        }
        let mut cascaded_atts = Vec::new();
        a.attachments.retain(|t| {
            if t.parent_id.as_deref() == Some(id) {
                if let Some(comp) = t.component.as_deref().filter(|s| !s.is_empty()) {
                    deleted_comps.push(comp.to_string());
                }
                cascaded_atts.push(t.id.clone());
                false
            } else {
                true
            }
        });
        a.welds.retain(|w| {
            if w.component_id.as_deref() == Some(id) {
                return false;
            }
            if let Some(ref aid) = w.attachment_id {
                if cascaded_atts.contains(aid) {
                    return false;
                }
            }
            if let Some(ref pair) = w.joint {
                if pair.iter().any(|p| p == id) {
                    return false;
                }
            }
            true
        });
        let has_remaining_main = !a.main_components.is_empty();
        let mut rev = store::save(&mut doc)?;
        for cname in &deleted_comps {
            delete_old_component_best_effort(cname)?;
        }
        let mut warnings: Vec<String> = Vec::new();
        if has_remaining_main {
            if let Err(err) = shell_head::sync_layout(&json!({})) {
                warnings.push(format!("删除主构件后自动重排失败，请手动执行「同步布局」：{err:?}"));
            }
            if let Ok(reloaded) = store::open(None) {
                rev = reloaded.data_revision;
            }
        }
        sync_host_parameters_best_effort();
        let mut resp = json!({
            "ok": true,
            "deleted_id": id,
            "deleted_kind": "main",
            "cascaded_attachments": cascaded_atts,
            "deleted_components": deleted_comps,
            "data_revision": rev,
        });
        if !warnings.is_empty() {
            resp["warnings"] = json!(warnings);
        }
        return Ok(resp);
    }

    if let Some(pos) = a.attachments.iter().position(|t| t.id == id) {
        let old_att = a.attachments.remove(pos);
        let orphaned_repads: Vec<String> = if old_att.kind == "nozzle_manhole" {
            old_att
                .params
                .get("tag")
                .and_then(Value::as_str)
                .map(|tag| {
                    a.attachments
                        .iter()
                        .filter(|t| {
                            t.kind == "repad"
                                && t.params
                                    .get("nozzle_tag")
                                    .and_then(Value::as_str)
                                    .map(|rt| rt.eq_ignore_ascii_case(tag))
                                    .unwrap_or(false)
                        })
                        .map(|t| t.id.clone())
                        .collect()
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        if let Some(feature) = old_att.params.get("opening_feature").and_then(Value::as_u64) {
            let _ = delete_opening_feature_best_effort(feature);
        }
        a.welds.retain(|w| w.attachment_id.as_deref() != Some(id));
        let comp = old_att.component.clone().filter(|s| !s.is_empty());
        let rev = store::save(&mut doc)?;
        if let Some(ref cname) = comp {
            delete_old_component_best_effort(cname)?;
        }
        let mut resp = json!({
            "ok": true,
            "deleted_id": id,
            "deleted_kind": "attachment",
            "deleted_components": comp.into_iter().collect::<Vec<_>>(),
            "data_revision": rev,
        });
        if !orphaned_repads.is_empty() {
            if let Some(obj) = resp.as_object_mut() {
                obj.insert("orphaned_repads".into(), json!(orphaned_repads));
            }
        }
        return Ok(resp);
    }

    Err(invalid("id", format!("未找到要删除的受管构件 ID：{id}")))
}

/// 若当前装配为立式（vertical），将刚在标准 +X 坐标系中建好的构件全部实体绕 Y 轴旋转 -90°（+X → +Z），
/// 并在正式运行模式下同步写回立式标高字段 `start_z_mm` / `abs_z_mm`。
fn apply_vertical_orientation_if_needed(reply: &mut Value, preview: bool) -> Result<(), PluginError> {
    let skip_rotation = reply
        .as_object_mut()
        .and_then(|obj| obj.remove("skip_vertical_rotation"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if skip_rotation {
        return Ok(());
    }
    if !is_vertical_assembly() {
        return Ok(());
    }
    let snap = store::load()?;
    let Some(mut doc) = snap.document else {
        return Ok(());
    };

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

    let fallback_body = reply.get("body").and_then(Value::as_str);
    rotate_components_to_vertical(&comp_names, fallback_body)?;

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

    let (snap, mut reply) = run_in_place_edit(
        &edit_id,
        if_revision,
        !shell_nozzles_will_rebuild,
        || builder(&clean_params),
    )?;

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

/// 将设备主控参数（PV_Di / PV_L / PV_Tn / PV_P）最佳努力同步到 SolidCraft 原生参数表。
/// 先读一次 `document.inspect(parameters=true)` 比对现有值：已一致的不再 `parameters.change`，
/// 缺失的直接 `parameters.add`；若取不到参数列表则退回原来的 change→失败再 add 逻辑。
pub fn sync_host_parameters_best_effort() {
    let Some((di, len, tn, p_mpa)) = store::with_document(|doc| {
        let doc = doc?;
        let a = doc.assembly()?;
        let sh = a.main_components.iter().find(|c| c.kind == "shell")?;
        let di = main_di_of(&sh.params);
        let len: f64 = a
            .main_components
            .iter()
            .filter(|c| c.kind == "shell")
            .filter_map(|c| c.params.get("length_mm").and_then(Value::as_f64))
            .sum();
        let tn = sh
            .params
            .get("nominal_thickness_mm")
            .and_then(Value::as_f64);
        let p_mpa = doc
            .tech_spec
            .chambers
            .iter()
            .filter_map(|c| c.design_pressure_mpa)
            .reduce(f64::max);
        Some((di, len, tn, p_mpa))
    })
    .ok()
    .flatten() else {
        return;
    };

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
    if pairs.is_empty() {
        return;
    }
    let host_params = cmd(
        "document.inspect",
        json!({ "bodies": false, "timeline": false, "sketch_counts": false, "parameters": true }),
    )
    .ok()
    .and_then(|reply| host_params_list(&reply));
    for (name, val, unit) in pairs {
        let expr = if unit == "mm" {
            format!("{val:.1} mm")
        } else {
            format!("{val:.3}")
        };
        let existing = host_params.as_ref().and_then(|arr| {
            arr.iter().find(|item| {
                item.get("name")
                    .and_then(Value::as_str)
                    .is_some_and(|n| n.eq_ignore_ascii_case(name))
            })
        });
        match existing {
            Some(item) if host_parameter_matches(item, val, unit) => continue,
            Some(_) => {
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
            None if host_params.is_some() => {
                let _ = cmd(
                    "parameters.add",
                    json!({ "name": name, "expression": expr }),
                );
            }
            None => {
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
    }
}

/// 宿主参数列表条目是否已与目标值一致（`expression` / `value` 任一可解析并落入容差）。
fn host_parameter_matches(item: &Value, target: f64, unit: &str) -> bool {
    let tol = if unit == "mm" { 0.05 } else { 1e-4 };
    ["expression", "value"].iter().any(|key| {
        item.get(*key)
            .and_then(parse_mm_value)
            .is_some_and(|v| (v - target).abs() <= tol)
    })
}

/// 解包宿主 `UiValue` 标签（`{"text":"1500"}` / `{"number":150}` / `{"integer":150}` / `{"flag":true}`）。
fn ui_scalar(v: &Value) -> Value {
    if let Some(obj) = v.as_object() {
        if let Some(t) = obj.get("text").or_else(|| obj.get("geometry-ref")) {
            return t.clone();
        }
        if let Some(n) = obj.get("number").or_else(|| obj.get("integer")) {
            return n.clone();
        }
        if let Some(b) = obj.get("flag") {
            return b.clone();
        }
    }
    v.clone()
}

fn ui_text(v: &Value) -> Option<String> {
    match ui_scalar(v) {
        Value::String(s) => Some(s.trim().to_string()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// 宿主 `document.inspect` 参数表数组：真实宿主返回 `params`，兼容 `parameters` 与裸数组。
fn host_params_list(reply: &Value) -> Option<Vec<Value>> {
    reply
        .get("params")
        .and_then(Value::as_array)
        .or_else(|| reply.get("parameters").and_then(Value::as_array))
        .or_else(|| reply.as_array())
        .cloned()
}

/// 从事件参数中提取列名：优先 `column`/`field`，其次列路径（如 `/nozzles/dn`）；表绑定 `/nozzles` 本身不是列。
fn inline_edit_column(params: &Value) -> Option<String> {
    let explicit = params
        .get("column")
        .or_else(|| params.get("field"))
        .and_then(Value::as_str);
    let from_path = params.get("path").and_then(Value::as_str).and_then(|p| {
        let trimmed = p.trim_end_matches('/');
        if trimmed == "/nozzles" {
            return None;
        }
        trimmed.rsplit('/').next()
    });
    explicit
        .or(from_path)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase)
}

/// 解析带单位或前缀的数值字符串（如 `"DN150"`、`"1600.0 mm"`、`"1.6 m"`、`"160 cm"`、`150`），统一换算为 mm / 度。
fn parse_mm_value(v: &Value) -> Option<f64> {
    let v = ui_scalar(v);
    if let Some(n) = v.as_f64() {
        return Some(n);
    }
    let s = v.as_str()?.trim();
    let lower = s.to_ascii_lowercase();
    if let Some(body) = lower.strip_suffix("mm") {
        return body.trim().parse::<f64>().ok();
    }
    if let Some(body) = lower.strip_suffix("cm") {
        return body.trim().parse::<f64>().ok().map(|x| x * 10.0);
    }
    if let Some(body) = lower.strip_suffix('m') {
        return body.trim().parse::<f64>().ok().map(|x| x * 1000.0);
    }
    let cleaned = s
        .trim_start_matches("DN")
        .trim_start_matches("dn")
        .trim_end_matches('°')
        .trim();
    cleaned.parse::<f64>().ok()
}

/// 处理右侧面板 `/nozzles` 表格内联编辑（`on_edit: pv-sync`）或编辑表单 change：
/// 将用户修改的 DN / 方位角 / 轴向坐标 / 位号写回对应管口或人孔并触发原位重建与二次级联。
/// 轴向坐标按整机绝对坐标（卧式 X / 立式 Z）解析后折算为相对父件 `left_tl` 的距离。
pub fn apply_inline_nozzle_edit(params: &Value) -> Result<Option<Value>, PluginError> {
    let Some(row_id) = params.get("row").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let Some(col) = inline_edit_column(params) else {
        return Ok(None);
    };
    let new_val = params.get("value").or_else(|| params.get("new_value"));
    let Some(new_val) = new_val.filter(|v| !v.is_null()) else {
        return Ok(None);
    };

    let Some((is_manhole, mut req_map, parent_is_head, slot_start, slot_len)) = store::with_document(|doc| {
        let doc = doc?;
        let a = doc.assembly()?;
        let att = a
            .attachments
            .iter()
            .find(|t| t.id == row_id && t.kind == "nozzle_manhole")?;
        let is_manhole = att.params.get("is_manhole").and_then(Value::as_bool) == Some(true);
        let mut req_map = att.params.clone();
        if let Some(ref pid) = att.parent_id {
            req_map.insert("parent_id".into(), json!(pid));
        }
        req_map.insert("edit_id".into(), json!(row_id));
        for k in ["body", "component_name", "if_revision", "opening_feature", "dirty"] {
            req_map.remove(k);
        }
        let was_cut = matches!(
            req_map.get("opening").and_then(Value::as_str),
            Some("cut") | Some("pending")
        );
        req_map.insert("cut_opening".into(), json!(was_cut));
        req_map.remove("opening");
        let parent_is_head = att
            .parent_id
            .as_deref()
            .and_then(|pid| a.main_components.iter().find(|c| c.id == pid))
            .map(|c| is_head_kind(&c.kind))
            .unwrap_or(false);
        let slot = att
            .parent_id
            .as_deref()
            .and_then(|pid| topology::layout(&a.main_components).ok().and_then(|slots| slots.into_iter().find(|s| s.id == pid)));
        let (slot_start, slot_len) = slot.map(|s| (s.start_mm, s.length_mm)).unwrap_or((0.0, 0.0));
        Some((is_manhole, req_map, parent_is_head, slot_start, slot_len))
    })?
    else {
        return Ok(None);
    };

    match col.as_str() {
        "dn" => {
            let dn = parse_mm_value(new_val)
                .ok_or_else(|| invalid("value", "公称直径 DN 必须为有效数值（如 150 或 DN150）"))?;
            req_map.insert("dn".into(), json!(dn));
            req_map.remove("pipe_od_mm");
        }
        "angle" | "angle_deg" => {
            let ang = parse_mm_value(new_val)
                .ok_or_else(|| invalid("value", "方位角必须为有效数值（0~360）"))?;
            req_map.insert("angle_deg".into(), json!(ang));
        }
        "axial" | "axial_pos_mm" => {
            if parent_is_head {
                return Err(invalid(
                    "value",
                    "封头管口不支持在表格中直接修改轴向坐标，请点击「编辑」在表单中调整偏心距 radial_offset_mm",
                ));
            }
            let ax = parse_mm_value(new_val)
                .ok_or_else(|| invalid("value", "轴向坐标必须为有效毫米数值"))?;
            let rel = inline_axial_to_left_tl(ax, slot_start, slot_len)?;
            req_map.insert("axial_ref".into(), json!("left_tl"));
            req_map.insert("axial_pos_mm".into(), json!(rel));
        }
        "tag" => {
            let tag = ui_text(new_val)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| invalid("value", "管口代号不能为空"))?;
            req_map.insert("tag".into(), json!(tag));
        }
        _ => return Ok(None),
    }

    let req = Value::Object(req_map);
    let reply = if is_manhole {
        execute_insert("insert-manhole", &req, manhole::insert)?
    } else {
        execute_insert("insert-nozzle", &req, nozzle::insert_nozzle)?
    };
    Ok(Some(reply))
}

/// 右侧面板 `/nozzles` 表格事件入口（`on_edit: pv-sync`）：
/// 宿主双击行只发 `{event:"edit", path:"/nozzles", row, value:null}`（不带列名与新值），
/// 此时把该管口当前 tag/dn/angle/axial 记入面板 `/edit/*` 编辑表单并记住行 ID；
/// 若事件自带列路径与值，则直接执行内联编辑。
pub fn handle_nozzle_table_event(params: &Value) -> Result<Option<Value>, PluginError> {
    let Some(row_id) = params
        .get("row")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
    else {
        return Ok(None);
    };
    let has_value = params.get("value").is_some_and(|v| !v.is_null());
    if has_value && inline_edit_column(params).is_some() {
        return apply_inline_nozzle_edit(params);
    }
    let Some((entry, fields)) = store::with_document(|doc| {
        let doc = doc?;
        let a = doc.assembly()?;
        let att = a
            .attachments
            .iter()
            .find(|t| t.id == row_id && t.kind == "nozzle_manhole")?;
        let is_manhole = att.params.get("is_manhole").and_then(Value::as_bool) == Some(true);
        let entry = if is_manhole { "insert-manhole" } else { "insert-nozzle" };
        let tag = att
            .params
            .get("tag")
            .and_then(Value::as_str)
            .unwrap_or(&att.id)
            .to_string();
        let dn = att.params.get("dn").and_then(Value::as_f64).unwrap_or(0.0);
        let angle = att
            .params
            .get("angle_deg")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let slots = topology::layout(&a.main_components).unwrap_or_default();
        let axial = topology::attachment_target(&a.orientation, att, &slots, &a.origin_mm)
            .or_else(|| {
                if a.orientation.eq_ignore_ascii_case("vertical") {
                    att.params.get("abs_z_mm").or_else(|| att.params.get("abs_x_mm"))
                } else {
                    att.params.get("abs_x_mm")
                }
                .and_then(Value::as_f64)
            })
            .unwrap_or(0.0);
        Some((
            entry,
            json!({ "tag": tag, "dn": dn, "angle": angle, "axial": axial }),
        ))
    })?
    else {
        return Ok(None);
    };
    store::pref_set_str("panel_edit_row", &row_id);
    Ok(Some(json!({
        "ok": true,
        "action": "edit_row",
        "row": row_id,
        "entry": entry,
        "fields": fields,
    })))
}

/// 面板 `/edit/*` 编辑表单 change 事件落盘：按记住的行 ID（或唯一管口）应用内联编辑。
pub fn apply_nozzle_form_change(path: &str, value: &Value) -> Result<Option<Value>, PluginError> {
    let col = path
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if !matches!(
        col.as_str(),
        "tag" | "dn" | "angle" | "angle_deg" | "axial" | "axial_pos_mm"
    ) {
        return Ok(None);
    }
    let target = store::pref_get_str("panel_edit_row")
        .or_else(|| store::pref_get_str("last_selected_row"))
        .filter(|r| !r.trim().is_empty())
        .or_else(|| {
            store::with_document(|doc| {
                let a = doc?.assembly()?;
                let mut nozzles = a
                    .attachments
                    .iter()
                    .filter(|t| t.kind == "nozzle_manhole");
                let first = nozzles.next()?;
                if nozzles.next().is_none() {
                    Some(first.id.clone())
                } else {
                    None
                }
            })
            .ok()
            .flatten()
        });
    let Some(target) = target else {
        return Err(invalid(
            "row",
            "未找到当前编辑的管口：请先双击管口清单中的一行载入编辑表单",
        ));
    };
    let synth = json!({
        "row": target,
        "column": col,
        "value": value,
    });
    let Some(reply) = apply_inline_nozzle_edit(&synth)? else {
        return Ok(None);
    };
    store::pref_set_str("panel_edit_row", &target);
    let mut out = reply;
    if let Some(obj) = out.as_object_mut() {
        obj.insert("action".into(), json!("inline_edit"));
        obj.insert("row".into(), json!(target));
        obj.insert("column".into(), json!(col));
    }
    Ok(Some(out))
}

/// 面板表格显示的整机绝对轴向坐标 → 相对父件 `left_tl` 距离（允许 0.5 mm 浮点容差）。
fn inline_axial_to_left_tl(ax: f64, slot_start: f64, slot_len: f64) -> Result<f64, PluginError> {
    let rel = ax - slot_start;
    if rel < -0.5 || rel > slot_len + 0.5 {
        return Err(invalid(
            "axial_pos_mm",
            format!(
                "轴向位置需在父件 0 ~ {:.1} mm 范围内（整机绝对坐标 {:.1} ~ {:.1}）",
                slot_len,
                slot_start,
                slot_start + slot_len
            ),
        ));
    }
    Ok(rel.clamp(0.0, slot_len))
}

/// 依据宿主参数表 PV_Di / PV_L / PV_Tn 计算首节筒节原位更新参数（按 diameter_basis 折算）。
/// 返回 None 表示与当前筒节一致、无需重建。
fn plan_host_parameter_update(
    sh_params: &Map<String, Value>,
    pv_di: Option<f64>,
    pv_l: Option<f64>,
    pv_tn: Option<f64>,
    shell_count: usize,
) -> Option<Map<String, Value>> {
    let basis_od = sh_params
        .get("diameter_basis")
        .and_then(Value::as_str)
        .map(|s| s.eq_ignore_ascii_case("OD"))
        .unwrap_or(false);
    let cur_di = main_di_of(sh_params);
    let cur_len = sh_params.get("length_mm").and_then(Value::as_f64);
    let cur_thk = sh_params
        .get("nominal_thickness_mm")
        .or_else(|| sh_params.get("thickness_mm"))
        .and_then(Value::as_f64);
    let pv_di = pv_di.filter(|v| *v >= 100.0);
    let pv_l = pv_l.filter(|v| *v >= 100.0);
    let pv_tn = pv_tn.filter(|v| *v >= 2.0);
    let di_changed = pv_di
        .zip(cur_di)
        .map(|(n, o)| (n - o).abs() >= 0.5)
        .unwrap_or(false);
    let tn_changed = pv_tn
        .zip(cur_thk)
        .map(|(n, o)| (n - o).abs() >= 0.5)
        .unwrap_or(false);
    let mut req_map = sh_params.clone();
    let mut changed = false;
    if tn_changed {
        if let Some(t) = pv_tn {
            req_map.insert("nominal_thickness_mm".into(), json!(t));
            changed = true;
        }
    }
    // OD 基准下 diameter_mm 存外径 d = Di + 2t；内径或壁厚变化都要按新 (Di, t) 反算外径。
    if di_changed || (basis_od && tn_changed) {
        let target_di = pv_di.or(cur_di);
        let target_t = pv_tn.or(cur_thk);
        if let (Some(di), Some(t)) = (target_di, target_t) {
            let new_d = if basis_od { di + 2.0 * t } else { di };
            let old_d = req_map.get("diameter_mm").and_then(Value::as_f64);
            if old_d.map(|d| (d - new_d).abs() >= 0.5).unwrap_or(true) {
                req_map.insert("diameter_mm".into(), json!(new_d));
                changed = true;
            }
        }
    }
    if shell_count == 1 {
        if let (Some(l), Some(cl)) = (pv_l, cur_len) {
            if (l - cl).abs() >= 0.5 {
                req_map.insert("length_mm".into(), json!(l));
                changed = true;
            }
        }
    }
    changed.then_some(req_map)
}

/// 双向宿主参数回读：读取 SolidCraft 原生参数表中的 `PV_Di` / `PV_L` / `PV_Tn`，
/// 若与首节筒节存在偏差（≥ 0.5 mm），自动以原位编辑方式驱动首节筒节与全设备级联更新。
pub fn sync_from_host_parameters() -> Result<Option<Value>, PluginError> {
    let Some((sh_id, sh_params, shell_count)) = store::with_document(|doc| {
        let a = doc?.assembly()?;
        let sh = a.main_components.iter().find(|c| c.kind == "shell")?;
        let shell_count = a.main_components.iter().filter(|c| c.kind == "shell").count();
        Some((sh.id.clone(), sh.params.clone(), shell_count))
    })?
    else {
        return Ok(None);
    };

    let param_reply = cmd(
        "document.inspect",
        json!({ "bodies": false, "timeline": false, "sketch_counts": false, "parameters": true }),
    )
    .ok();
    let Some(param_reply) = param_reply else {
        return Ok(None);
    };
    let Some(arr) = host_params_list(&param_reply) else {
        return Ok(None);
    };

    let lookup_param = |target: &str| -> Option<f64> {
        arr.iter().find_map(|item| {
            let name = item.get("name").and_then(Value::as_str)?;
            if !name.eq_ignore_ascii_case(target) {
                return None;
            }
            let expr_val = item.get("expression").and_then(parse_mm_value);
            let raw_val = item.get("value").and_then(|v| {
                let n = parse_mm_value(v)?;
                let unit = item
                    .get("unit")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase();
                Some(match unit.as_str() {
                    "m" | "meter" | "meters" => n * 1000.0,
                    "cm" => n * 10.0,
                    _ => n,
                })
            });
            expr_val.or(raw_val)
        })
    };

    let Some(mut req_map) = plan_host_parameter_update(
        &sh_params,
        lookup_param("PV_Di"),
        lookup_param("PV_L"),
        lookup_param("PV_Tn"),
        shell_count,
    ) else {
        return Ok(None);
    };
    let _ = &mut req_map;

    req_map.insert("edit_id".into(), json!(sh_id));
    for k in ["body", "component_name", "if_revision", "dirty"] {
        req_map.remove(k);
    }
    let req = Value::Object(req_map);
    let reply = execute_insert("insert-shell", &req, shell_head::insert_shell)?;
    Ok(Some(reply))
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
