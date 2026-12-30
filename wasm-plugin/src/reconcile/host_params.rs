//! SolidCraft 原生参数表与设备主控参数双向桥接。

use super::*;
use super::inline_edit::parse_mm_value;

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
pub(super) fn host_parameter_matches(item: &Value, target: f64, unit: &str) -> bool {
    let tol = if unit == "mm" { 0.05 } else { 1e-4 };
    ["expression", "value"].iter().any(|key| {
        item.get(*key)
            .and_then(parse_mm_value)
            .is_some_and(|v| (v - target).abs() <= tol)
    })
}


/// 宿主 `document.inspect` 参数表数组：真实宿主返回 `params`，兼容 `parameters` 与裸数组。
pub(super) fn host_params_list(reply: &Value) -> Option<Vec<Value>> {
    reply
        .get("params")
        .and_then(Value::as_array)
        .or_else(|| reply.get("parameters").and_then(Value::as_array))
        .or_else(|| reply.as_array())
        .cloned()
}


/// 依据宿主参数表 PV_Di / PV_L / PV_Tn 计算首节筒节原位更新参数（按 diameter_basis 折算）。
/// 返回 None 表示与当前筒节一致、无需重建。
pub(super) fn plan_host_parameter_update(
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

