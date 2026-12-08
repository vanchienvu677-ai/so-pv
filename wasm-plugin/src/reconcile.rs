//! 声明式原位编辑与依赖级联重建引擎（借鉴 vcad 稳定 node_id + cascade 更新机制）。
//!
//! 职责：
//! 1. 当 `insert-*` 传入非空 `edit_id`（且非预览模式）时，按「删旧组件 → 重建新体 → 恢复原稳定 ID 与槽位顺序」
//!    完成原位替换，彻底告别“改尺寸只能删了重画”；
//! 2. 依赖级联（Cascade）：
//!    - 主构件（筒节/封头/锥段）修改后自动调用 `geometry::sync_layout` 对齐串联坐标；
//!    - 筒节内径 `diameter_mm` 变化时，自动级联更新同径封头与挂靠在该筒节上的鞍座/设备法兰，保持径向一致；
//! 3. 宿主参数表桥接：将整机主控参数（`PV_Di` / `PV_L` / `PV_Tn` / `PV_P`）最佳努力同步至 SolidCraft 原生参数面板。

use crate::accessory;
use crate::coil;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::geometry;
use crate::internal;
use crate::saddle;
use crate::schema::Document;
use crate::store::{self, cmd};
use crate::vessel_flange;
use serde_json::{json, Map, Value};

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

fn capture_and_remove_old(edit_id: &str) -> Result<EditSnapshot, PluginError> {
    let mut doc = store::open(None)?;
    let a = doc.assembly_mut();

    if let Some(pos) = a.main_components.iter().position(|c| c.id == edit_id) {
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
        if let Some(ref cname) = comp {
            let _ = cmd("component.delete", json!({ "name": cname }));
        }
        store::save(&mut doc)?;
        return Ok(EditSnapshot {
            is_main: true,
            index: pos,
            old_id: old.id,
            old_kind: old.kind,
            old_component: comp,
            old_di_mm: old_di,
        });
    }

    if let Some(pos) = a.attachments.iter().position(|t| t.id == edit_id) {
        let old = a.attachments.remove(pos);
        a.welds
            .retain(|w| w.attachment_id.as_deref() != Some(edit_id));
        let comp = old.component.clone().filter(|s| !s.is_empty());
        if let Some(ref cname) = comp {
            let _ = cmd("component.delete", json!({ "name": cname }));
        }
        store::save(&mut doc)?;
        return Ok(EditSnapshot {
            is_main: false,
            index: pos,
            old_id: old.id,
            old_kind: old.kind,
            old_component: comp,
            old_di_mm: None,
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
        if let Some(cur_pos) = a.main_components.iter().position(|c| c.id == new_id) {
            let mut item = a.main_components.remove(cur_pos);
            item.id = snap.old_id.clone();
            let target_idx = snap.index.min(a.main_components.len());
            a.main_components.insert(target_idx, item);
            for w in &mut a.welds {
                if w.component_id.as_deref() == Some(new_id) {
                    w.component_id = Some(snap.old_id.clone());
                }
                if let Some(ref mut pair) = w.joint {
                    for s in pair.iter_mut() {
                        if s == new_id {
                            *s = snap.old_id.clone();
                        }
                    }
                }
            }
        }
    } else if let Some(cur_pos) = a.attachments.iter().position(|t| t.id == new_id) {
        let mut item = a.attachments.remove(cur_pos);
        item.id = snap.old_id.clone();
        let target_idx = snap.index.min(a.attachments.len());
        a.attachments.insert(target_idx, item);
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
fn cascade_shell_diameter(shell_id: &str, old_di: f64, new_di: f64) -> Vec<String> {
    if (new_di - old_di).abs() < 1e-3 {
        return Vec::new();
    }
    let Ok(snap) = store::load() else {
        return Vec::new();
    };
    let Some(doc) = snap.document else {
        return Vec::new();
    };
    let Some(a) = doc.assembly() else {
        return Vec::new();
    };

    let mut cascaded = Vec::new();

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
            "elliptical_head" => run_in_place_edit(&hid, || geometry::insert_head(&req)),
            "dished_head" => run_in_place_edit(&hid, || geometry::insert_dished_head(&req)),
            "spherical_head" => run_in_place_edit(&hid, || geometry::insert_spherical_head(&req)),
            "flat_head" => run_in_place_edit(&hid, || geometry::insert_flat_head(&req)),
            _ => continue,
        };
        if res.is_ok() {
            cascaded.push(hid);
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
            let placement = aparams.get("placement").and_then(|v| v.as_str()).unwrap_or("internal");
            let rec_d = if placement == "external" { new_di + 140.0 } else { (new_di - 200.0).max(200.0) };
            aparams.insert("coil_diameter_mm".into(), json!(rec_d));
        } else if matches!(akind.as_str(), "demister" | "packing_support" | "liquid_distributor" | "liquid_collector") {
            aparams.insert("diameter_mm".into(), json!(new_di));
        }
        let req = Value::Object(aparams);
        let res = match akind.as_str() {
            "saddle" => run_in_place_edit(&aid, || saddle::insert(&req)),
            "vessel_flange" => run_in_place_edit(&aid, || vessel_flange::insert(&req)),
            "heating_coil" => run_in_place_edit(&aid, || coil::insert(&req)),
            "platform" | "ladder" => run_in_place_edit(&aid, || accessory::insert(&req)),
            _ => run_in_place_edit(&aid, || internal::insert(&req)),
        };
        if res.is_ok() {
            cascaded.push(aid);
        }
    }

    cascaded
}

fn run_in_place_edit<F>(edit_id: &str, builder: F) -> Result<Value, PluginError>
where
    F: FnOnce() -> Result<Value, PluginError>,
{
    let snap = capture_and_remove_old(edit_id)?;
    let mut reply = builder()?;
    if let Some(new_id) = reply.get("id").and_then(|v| v.as_str()).map(str::to_string) {
        restore_identity_and_slot(&snap, &new_id)?;
        if let Some(obj) = reply.as_object_mut() {
            obj.insert("id".into(), json!(snap.old_id));
            obj.insert("edited".into(), json!(true));
        }
    }
    Ok(reply)
}

/// 统一执行入口：若 `params` 携带 `edit_id`（且非预览模式），执行原位替换 + 依赖级联 + 自动串联重排；
/// 否则直接透传执行新建逻辑。
/// 若当前装配为立式（vertical），将刚在标准 +X 坐标系中建好的实体绕 Y 轴旋转 -90°（+X → +Z）。
pub fn apply_vertical_orientation_if_needed(reply: &Value) {
    let Ok(snap) = store::load() else {
        return;
    };
    let is_vert = snap
        .document
        .as_ref()
        .and_then(|d| d.assembly())
        .map(|a| a.orientation.eq_ignore_ascii_case("vertical"))
        .unwrap_or(false);
    if !is_vert {
        return;
    }
    if let Some(body) = reply.get("body").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
        let _ = cmd(
            "solid.move",
            json!({
                "bodies": [body],
                "origin": [0.0, 0.0, 0.0],
                "axis": [0.0, 1.0, 0.0],
                "angle": -90.0,
            }),
        );
    }
}

/// 若原位编辑的是已在父筒节上真实挖孔（opening == cut）的管口/人孔，先自动重建父筒节补平旧孔。
fn heal_cut_parent_shell_if_needed(edit_id: &str) -> Option<String> {
    let snap = store::load().ok()?;
    let doc = snap.document?;
    let a = doc.assembly()?;
    let att = a.attachments.iter().find(|t| t.id == edit_id)?;
    if att.kind != "nozzle_manhole" || att.params.get("opening").and_then(|v| v.as_str()) != Some("cut") {
        return None;
    }
    let pid = att.parent_id.as_deref()?;
    let parent = a.main_components.iter().find(|c| c.id == pid && c.kind == "shell")?;
    let mut sh_params = parent.params.clone();
    sh_params.remove("body");
    sh_params.remove("component_name");
    sh_params.remove("if_revision");
    let req = Value::Object(sh_params);
    if run_in_place_edit(pid, || geometry::insert_shell(&req)).is_ok() {
        Some(pid.to_string())
    } else {
        None
    }
}

pub fn execute_insert<F>(entry: &str, params: &Value, builder: F) -> Result<Value, PluginError>
where
    F: FnOnce(&Value) -> Result<Value, PluginError>,
{
    let preview = store::is_preview();
    let Some(edit_id) = extract_edit_id(params).filter(|_| !preview) else {
        let reply = builder(params)?;
        if !preview {
            apply_vertical_orientation_if_needed(&reply);
            if let Some(cid) = reply.get("id").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                store::pref_set_str("last_selected_row", cid);
            }
            sync_host_parameters_best_effort();
        }
        return Ok(reply);
    };

    let healed_parent = heal_cut_parent_shell_if_needed(&edit_id);

    let mut clean_params = params.clone();
    if let Some(obj) = clean_params.as_object_mut() {
        obj.remove("if_revision");
        obj.remove("edit_id");
    }

    let snap = capture_and_remove_old(&edit_id)?;
    let mut reply = builder(&clean_params)?;
    if let Some(new_id) = reply.get("id").and_then(|v| v.as_str()).map(str::to_string) {
        restore_identity_and_slot(&snap, &new_id)?;
        if let Some(obj) = reply.as_object_mut() {
            obj.insert("id".into(), json!(snap.old_id));
            obj.insert("edited".into(), json!(true));
        }
    }
    apply_vertical_orientation_if_needed(&reply);
    store::pref_set_str("last_selected_row", &snap.old_id);

    let mut cascaded = Vec::new();
    if let Some(hp) = healed_parent {
        cascaded.push(hp);
    }
    if snap.old_kind == "shell" {
        if let (Some(old_di), Some(new_di)) = (
            snap.old_di_mm,
            clean_params.get("diameter_mm").and_then(|v| v.as_f64()),
        ) {
            cascaded.extend(cascade_shell_diameter(&snap.old_id, old_di, new_di));
        }
    }

    if snap.is_main || entry == "insert-shell" {
        let _ = geometry::sync_layout(&json!({}));
    }

    if let Some(obj) = reply.as_object_mut() {
        if !cascaded.is_empty() {
            obj.insert("cascaded_ids".into(), json!(cascaded));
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
    let tn = sh.params.get("nominal_thickness_mm").and_then(|v| v.as_f64());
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
        if cmd("parameters.change", json!({ "name": name, "expression": expr })).is_err() {
            let _ = cmd("parameters.add", json!({ "name": name, "expression": expr }));
        }
    }
}

/// 供单元测试：提取受筒节直径变化影响的下游构件 ID 列表（纯函数）。
pub fn dependent_ids_for_shell_diameter(doc: &Document, shell_id: &str, old_di: f64) -> Vec<String> {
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
            params: json!({ "diameter_mm": 1600.0 }).as_object().cloned().unwrap(),
            extra: Map::new(),
        });
        a.main_components.push(MainComponent {
            id: "shell_1".into(),
            kind: "shell".into(),
            component: "SHELL_1".into(),
            params: json!({ "diameter_mm": 1600.0 }).as_object().cloned().unwrap(),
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
}
