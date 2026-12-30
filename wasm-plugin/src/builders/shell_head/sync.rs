//! 主构件与附属件串联重排（`pv-sync`）。

use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::store::{self, cmd};
use crate::topology;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Deserialize, Default)]
struct RevisionInput {
    #[serde(default)]
    if_revision: Option<u64>,
}

/// 按串联拓扑重排主构件：只做刚体平移，位移量 = 目标起点 − 已记起点，天然幂等。
pub fn sync_layout(raw: &Value) -> Result<Value, PluginError> {
    let input: RevisionInput = if raw.is_null() {
        RevisionInput::default()
    } else {
        serde_json::from_value(raw.clone())
            .map_err(|e| invalid("if_revision", format!("数据修订号格式错误：{e}")))?
    };
    let mut doc = store::open(input.if_revision)?;
    let assembly = doc.assembly().cloned().unwrap_or_default();
    let vertical = assembly.orientation.eq_ignore_ascii_case("vertical");
    let slots = topology::layout(&assembly.main_components).map_err(|e| invalid("assembly", e))?;
    let origin = assembly.origin_mm;

    // 预先一次性拉取各组件下真实实体清单，平移时整组件（含 sub_bodies）同步移动，防止多实体撕裂。
    let mut comp_bodies: HashMap<String, Vec<String>> = HashMap::new();
    if let Ok(list) = cmd("component.list", json!({ "compact": true, "bodies": true })) {
        if let Some(arr) = list.get("components").and_then(Value::as_array) {
            for item in arr {
                if let Some(name) = item.get("name").and_then(Value::as_str) {
                    let bodies: Vec<String> = item
                        .get("bodies")
                        .and_then(Value::as_array)
                        .map(|bs| {
                            bs.iter()
                                .filter_map(|v| {
                                    v.as_str()
                                        .or_else(|| v.get("name").and_then(Value::as_str))
                                        .map(str::to_string)
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    if !bodies.is_empty() {
                        comp_bodies.insert(name.to_string(), bodies);
                    }
                }
            }
        }
    }

    // 位移轴向：卧式 X，立式 Z。
    let mut moved: Vec<Value> = Vec::new();
    let move_by = |component: &str,
                   primary_body: &str,
                   params: &serde_json::Map<String, Value>,
                   delta: f64,
                   axis: usize|
     -> Result<(), PluginError> {
        let mut bodies: Vec<String> = comp_bodies
            .get(component)
            .cloned()
            .unwrap_or_else(|| {
                let mut v = vec![primary_body.to_string()];
                if let Some(subs) = params.get("sub_bodies").and_then(Value::as_array) {
                    for s in subs {
                        if let Some(sb) = s.as_str() {
                            if !v.iter().any(|x| x == sb) {
                                v.push(sb.to_string());
                            }
                        }
                    }
                }
                v
            });
        if bodies.is_empty() {
            bodies.push(primary_body.to_string());
        }
        // 位移特征归目标组件，之后编辑其他构件时不能连带删掉这次位移。
        cmd("component.activate", json!({ "component": component }))?;
        let mut translate = [0.0_f64; 3];
        translate[axis] = delta;
        cmd(
            "solid.move",
            json!({ "bodies": bodies, "translate": translate }),
        )?;
        Ok(())
    };

    let total_steps = (slots.len() + assembly.attachments.len()).max(1) as f32;
    for (idx, slot) in slots.iter().enumerate() {
        crate::core::pipeline::check_cancelled()?;
        control::progress((idx as f32) / total_steps, &format!("重排主构件 {}", slot.id));
        let (body, stored) = {
            let c = &assembly.main_components[idx];
            let stored_val = if vertical {
                c.params
                    .get("start_z_mm")
                    .or_else(|| c.params.get("start_x_mm"))
            } else {
                c.params.get("start_x_mm")
            };
            (
                c.params
                    .get("body")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                stored_val.and_then(|v| v.as_f64()).unwrap_or(slot.start_mm),
            )
        };
        let delta = slot.start_mm - stored;
        if delta.abs() < 1e-6 {
            continue;
        }
        let Some(body) = body else {
            return Err(invalid(
                "assembly",
                format!("主构件 {} 没有记录 body，无法重排（请重新插入）", slot.id),
            ));
        };
        let axis = if vertical { 2usize } else { 0usize };
        let component = &assembly.main_components[idx].component;
        move_by(
            component,
            &body,
            &assembly.main_components[idx].params,
            delta,
            axis,
        )?;
        let stored_key = if vertical { "start_z_mm" } else { "start_x_mm" };
        doc.assembly_mut().main_components[idx]
            .params
            .insert(stored_key.into(), json!(slot.start_mm));
        if vertical {
            doc.assembly_mut().main_components[idx]
                .params
                .insert("start_x_mm".into(), json!(slot.start_mm));
        }
        let axis_name = if vertical { "z_mm" } else { "x_mm" };
        moved.push(json!({ "id": slot.id, "d_mm": delta, axis_name: slot.start_mm }));
    }

    // 附属件跟随父件：目标位置由拓扑重新推导，位移 = 目标 − 已记（幂等）。
    // 卧式：axial_ref + axial_pos_mm → abs_x_mm；立式：elevation_datum + elevation_mm（或 axial_ref 兜底）→ abs_z_mm。
    for (idx, att) in assembly.attachments.iter().enumerate() {
        crate::core::pipeline::check_cancelled()?;
        control::progress(
            ((slots.len() + idx) as f32) / total_steps,
            &format!("重排附属件 {}", att.id),
        );
        let Some(target) = topology::attachment_target_in_assembly(
            &assembly.orientation,
            att,
            &assembly.main_components,
            &slots,
            &origin,
        ) else {
            continue;
        };
        let (body, stored) = if vertical {
            (
                att.params
                    .get("body")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                att.params
                    .get("abs_z_mm")
                    .or_else(|| att.params.get("abs_x_mm"))
                    .and_then(|v| v.as_f64()),
            )
        } else {
            (
                att.params
                    .get("body")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                att.params.get("abs_x_mm").and_then(|v| v.as_f64()),
            )
        };
        let (Some(body), Some(stored)) = (body, stored) else {
            continue;
        };
        let delta = target - stored;
        if delta.abs() < 1e-6 {
            continue;
        }
        let axis = if vertical { 2usize } else { 0usize };
        let component = att.component.as_deref().ok_or_else(|| {
            invalid(
                "assembly",
                format!("附属件 {} 没有记录组件，无法重排", att.id),
            )
        })?;
        move_by(component, &body, &att.params, delta, axis)?;
        let stored_key = if vertical { "abs_z_mm" } else { "abs_x_mm" };
        let att_params = &mut doc.assembly_mut().attachments[idx].params;
        att_params.insert(stored_key.into(), json!(target));
        if vertical {
            att_params.insert("abs_x_mm".into(), json!(target));
            if att_params.get("elevation_auto").and_then(Value::as_bool) == Some(true) {
                att_params.insert("elevation_mm".into(), json!(target - origin[2]));
            }
        }
        let axis_name = if vertical { "z_mm" } else { "x_mm" };
        moved.push(json!({ "id": att.id, "d_mm": delta, axis_name: target }));
    }

    let revision = if moved.is_empty() {
        doc.data_revision
    } else {
        store::save(&mut doc)?
    };
    // 重排后扫描未纳管构件与受管串联包络的轴向重叠（卧式 X / 立式 Z）：只报告，绝不移动/修改它们。
    let conflicts = crate::adopt::scan_conflicts(&slots, vertical)?;
    Ok(json!({
        "ok": true,
        "moved": moved,
        "conflicts": conflicts,
        "data_revision": revision,
    }))
}
