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
    store::load()
        .ok()
        .and_then(|s| s.document)
        .and_then(|d| {
            d.assembly()
                .map(|a| a.orientation.eq_ignore_ascii_case("vertical"))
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
    old_di_mm: Option<f64>,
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
    params.get("diameter_mm").and_then(|v| v.as_f64())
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
            cut_children,
        });
    }

    if let Some(pos) = a.attachments.iter().position(|t| t.id == edit_id) {
        let old = a.attachments.remove(pos);
        // 旧版开孔特征挂在父壳体组件内；重建前先按记录的特征 id 删除，
        // 否则原位编辑会留下旧孔并在同一位置再切一刀。
        if let Some(feature) = old.params.get("opening_feature").and_then(Value::as_u64) {
            delete_opening_feature_best_effort(feature)?;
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

/// 级联单次快速命令的安全重建件数保险上限（与真实 `host_calls` 预算保护配合使用）。
const MAX_CASCADE_ITEMS_PER_RUN: usize = 10;

/// 估算单个构件级联重建所需宿主调用数，用于防止撞穿 SolidCraft 256 host_calls 硬上限。
fn estimated_cascade_calls(kind: &str) -> u32 {
    match kind {
        "saddle" => 95,
        "vertical_support" => 85,
        "tube_bundle" => 70,
        "nozzle_manhole" => 55,
        "vessel_flange" => 35,
        "elliptical_head" | "dished_head" | "spherical_head" | "flat_head" => 25,
        _ => 30,
    }
}

/// 检查当前剩余宿主调用预算是否足够重建下一件构件并保留收尾余量。
fn has_cascade_budget(est_calls: u32) -> bool {
    store::host_calls_used() + est_calls + store::HOST_CALL_RESERVE <= store::HOST_CALL_LIMIT
}

/// `reconcile_pending_and_dirty` 返回值：`(已补算构件 ID, 已补切开孔 ID, 失败详情)`。
pub type ReconcilePendingResult = (Vec<String>, Vec<String>, Vec<Value>);

/// `cascade_shell_diameter` 返回值：`(已级联构件 ID, 失败详情, 延迟补算构件 ID)`。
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
        "repad" | "platform" | "ladder" | "lifting_lug" | "nameplate" | "earthing_lug"
        | "sight_glass" | "level_gauge" | "safety_valve" | "rupture_disc" | "breather_valve"
        | "flame_arrestor" | "elbow" | "demister" | "impingement_plate" | "vortex_breaker"
        | "packing_support" | "insulation_ring" | "tray_support_ring" | "liquid_distributor"
        | "liquid_collector" => Some(3),
        _ => None,
    }
}

/// 当筒节直径变化时，按拓扑层级（封头 → 支座/法兰/加强圈/管束/盘管 → 管口/人孔 → 补强圈/内件/附件）
/// 级联重建全部径向挂靠件；超出单次宿主调用预算的构件标记 `dirty: true`（或 `opening: "pending"`）交由后续补算。
fn cascade_shell_diameter(
    shell_id: &str,
    old_di: f64,
    new_di: f64,
) -> Result<CascadeResult, PluginError> {
    if (new_di - old_di).abs() < 1e-3 {
        return Ok((Vec::new(), Vec::new(), Vec::new()));
    }
    let Ok(snap) = store::load() else {
        return Ok((Vec::new(), Vec::new(), Vec::new()));
    };
    let Some(doc) = snap.document else {
        return Ok((Vec::new(), Vec::new(), Vec::new()));
    };
    let Some(a) = doc.assembly() else {
        return Ok((Vec::new(), Vec::new(), Vec::new()));
    };

    let mut cascaded = Vec::new();
    let mut failures = Vec::new();
    let mut deferred = Vec::new();
    let mut budget_used = 0usize;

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
        let est = estimated_cascade_calls(&hkind);
        if budget_used >= MAX_CASCADE_ITEMS_PER_RUN || !has_cascade_budget(est) {
            deferred.push(hid);
            continue;
        }
        budget_used += 1;
        hparams.insert("diameter_mm".into(), json!(new_di));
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

    // 2) 全部径向挂靠在该筒节上的附属件按层级顺序级联重建
    let mut matching_atts: Vec<DirtyAttachment> = a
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
    matching_atts.sort_by_key(|att| att.tier);

    for att in matching_atts {
        let est = estimated_cascade_calls(&att.kind);
        if budget_used >= MAX_CASCADE_ITEMS_PER_RUN || !has_cascade_budget(est) {
            deferred.push(att.id);
            continue;
        }
        budget_used += 1;
        match rebuild_attachment_for_shell(shell_id, new_di, &att.id, &att.kind, att.params)? {
            Ok(_) => cascaded.push(att.id),
            Err(error) => failures.push(json!({ "id": att.id, "error": format!("{error:?}") })),
        }
    }

    if !deferred.is_empty() {
        if let Ok(mut d) = store::open(None) {
            let asm = d.assembly_mut();
            for did in &deferred {
                if let Some(mc) = asm.main_components.iter_mut().find(|c| c.id == *did) {
                    mc.params.insert("dirty".into(), json!(true));
                    // 记录待更新的目标直径，防止变径容器在 pv-sync 补算时误取第一个筒节直径。
                    mc.params.insert("pending_diameter_mm".into(), json!(new_di));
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
        | "elbow" => run_cascade_edit(aid, || accessory::insert(&req)),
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
        hparams.insert("diameter_mm".into(), json!(di));
    }
    hparams.remove("body");
    hparams.remove("component_name");
    hparams.remove("if_revision");
}

/// 在 `pv-sync`（长时 job 预算）中自动补算此前因预算限流标记为 `dirty: true` 的构件与 `opening: "pending"` 的开孔。
/// 若文档中没有任何待补项，零写入直接返回，不递增 `data_revision`。
pub fn reconcile_pending_and_dirty() -> Result<ReconcilePendingResult, PluginError> {
    let Ok(snap) = store::load() else {
        return Ok((Vec::new(), Vec::new(), Vec::new()));
    };
    let Some(doc) = snap.document else {
        return Ok((Vec::new(), Vec::new(), Vec::new()));
    };
    let Some(a) = doc.assembly() else {
        return Ok((Vec::new(), Vec::new(), Vec::new()));
    };

    let dirty_heads: Vec<(String, String, Map<String, Value>)> = a
        .main_components
        .iter()
        .filter(|c| {
            is_head_kind(&c.kind) && c.params.get("dirty").and_then(Value::as_bool) == Some(true)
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

    let mut pending_by_parent: Vec<(String, Vec<CutChildSpec>)> = Vec::new();
    for t in &a.attachments {
        let is_dirty = t.params.get("dirty").and_then(Value::as_bool) == Some(true);
        let is_pending = t.params.get("opening").and_then(Value::as_str) == Some("pending");
        if !is_dirty && is_pending {
            if let Some(pid) = t.parent_id.as_deref().filter(|s| !s.is_empty()) {
                let spec = CutChildSpec {
                    att_id: t.id.clone(),
                    params: t.params.clone(),
                };
                if let Some((_, list)) = pending_by_parent.iter_mut().find(|(p, _)| p == pid) {
                    list.push(spec);
                } else {
                    pending_by_parent.push((pid.to_string(), vec![spec]));
                }
            }
        }
    }

    if dirty_heads.is_empty() && dirty_atts.is_empty() && pending_by_parent.is_empty() {
        return Ok((Vec::new(), Vec::new(), Vec::new()));
    }

    let default_shell_di = a
        .main_components
        .iter()
        .find(|c| c.kind == "shell")
        .and_then(|c| main_di_of(&c.params));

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
        let parent_di = a
            .main_components
            .iter()
            .find(|c| c.id == pid)
            .and_then(|c| main_di_of(&c.params))
            .or(default_shell_di);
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

    let is_vert = a.orientation.eq_ignore_ascii_case("vertical");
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
        if has_remaining_main {
            let _ = shell_head::sync_layout(&json!({}));
            if let Ok(reloaded) = store::open(None) {
                rev = reloaded.data_revision;
            }
        }
        sync_host_parameters_best_effort();
        return Ok(json!({
            "ok": true,
            "deleted_id": id,
            "deleted_kind": "main",
            "cascaded_attachments": cascaded_atts,
            "deleted_components": deleted_comps,
            "data_revision": rev,
        }));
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

    // 若本次为筒节直径变更，挂靠管口/人孔将由级联阶段整体按新径重建并重新开孔，
    // 因此仅在直径未变时直接复现旧开孔，避免重复切孔。
    let shell_di_will_change = entry == "insert-shell"
        && clean_params
            .get("diameter_mm")
            .and_then(Value::as_f64)
            .and_then(|new_di| {
                store::load().ok().and_then(|s| {
                    s.document
                        .and_then(|d| {
                            d.assembly().and_then(|a| {
                                a.main_components
                                    .iter()
                                    .find(|c| c.id == edit_id)
                                    .and_then(|c| main_di_of(&c.params))
                            })
                        })
                        .map(|old_di| (new_di - old_di).abs() >= 1e-3)
                })
            })
            .unwrap_or(false);

    let (snap, mut reply) = run_in_place_edit(
        &edit_id,
        if_revision,
        !shell_di_will_change,
        || builder(&clean_params),
    )?;
    let (cascaded, cascade_failures, deferred_ids) = match (
        snap.old_di_mm,
        clean_params.get("diameter_mm").and_then(Value::as_f64),
    ) {
        (Some(old_di), Some(new_di)) if snap.old_kind == "shell" => {
            cascade_shell_diameter(&snap.old_id, old_di, new_di)?
        }
        _ => (Vec::new(), Vec::new(), Vec::new()),
    };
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
}
