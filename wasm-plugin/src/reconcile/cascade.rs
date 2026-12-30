//! 主构件修改后的依赖级联（Cascade）与脏标记补算。

use super::*;

/// 级联单次快速命令的安全重建件数保险上限（job 入口放宽至 64 件，配合真实 `host_calls` 预算保护使用）。
pub(super) const MAX_CASCADE_ITEMS_PER_RUN: usize = 10;

pub(super) const MAX_CASCADE_ITEMS_JOB: usize = 64;


pub(super) fn max_cascade_items() -> usize {
    if store::is_job_budget() {
        MAX_CASCADE_ITEMS_JOB
    } else {
        MAX_CASCADE_ITEMS_PER_RUN
    }
}


/// 估算单个构件级联重建所需宿主调用数，用于防止撞穿宿主调用预算硬上限。
pub(super) fn estimated_cascade_calls(kind: &str) -> u32 {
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
pub(super) fn has_cascade_budget(est_calls: u32) -> bool {
    store::host_calls_used() + est_calls + store::HOST_CALL_RESERVE
        <= store::effective_host_call_limit()
}


/// `reconcile_pending_and_dirty` 返回值：`(已补算构件 ID, 已补切开孔 ID, 失败详情)`。
pub type ReconcilePendingResult = (Vec<String>, Vec<String>, Vec<Value>);


/// 级联更新返回值：`(已级联构件 ID, 失败详情, 延迟补算构件 ID)`。
pub(super) type CascadeResult = (Vec<String>, Vec<Value>, Vec<String>);


pub(super) struct DirtyAttachment {
    tier: u8,
    id: String,
    kind: String,
    parent_id: Option<String>,
    params: Map<String, Value>,
}


pub(super) fn cascade_tier(kind: &str) -> Option<u8> {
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


pub(super) fn mark_deferred_dirty(deferred: &[String], pending_di: Option<f64>) {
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
pub(super) fn cascade_shell_diameter(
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
pub(super) fn cascade_shell_length(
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
pub(super) fn cascade_shell_thickness(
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
pub(super) fn cascade_nozzle_dependents(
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
pub(super) fn rebuild_attachment_for_shell(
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
pub(super) fn prepare_dirty_head_params(hparams: &mut Map<String, Value>, default_shell_di: Option<f64>) {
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

