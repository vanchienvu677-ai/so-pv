//! 动态表单公共辅助函数（字段读取、父构件拾取/回填、材质与压力等级常量）。

use crate::schema::MainComponent;
use serde_json::{json, Map, Value};

pub(crate) const PN_RATINGS: &[&str] = &[
    "PN6", "PN10", "PN16", "PN25", "PN40", "PN63", "PN100", "PN160",
];

pub(crate) const CLASS_RATINGS: &[&str] = &[
    "Class 150",
    "Class 300",
    "Class 600",
    "Class 900",
    "Class 1500",
    "Class 2500",
];


pub(crate) fn str_val<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key)
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

pub(crate) fn num_val(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(|x| x.as_f64())
}

pub(crate) fn bool_val(v: &Value, key: &str) -> Option<bool> {
    v.get(key).and_then(|x| x.as_bool())
}

/// 从 `x-solidcraft-selection` 的 `target_body` 视口拾取结果中反查匹配的父构件 ID。
pub(crate) fn picked_parent_id(values: &Value, candidates: &[&MainComponent]) -> Option<String> {
    let arr = values.get("target_body")?.as_array()?;
    let first = arr.first()?;
    let picked = first
        .as_str()
        .or_else(|| first.get("body").and_then(|v| v.as_str()))
        .or_else(|| first.get("name").and_then(|v| v.as_str()))
        .or_else(|| first.get("component").and_then(|v| v.as_str()))
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    candidates
        .iter()
        .find(|c| {
            c.id == picked
                || c.component == picked
                || c.params.get("body").and_then(|v| v.as_str()) == Some(picked)
        })
        .map(|c| c.id.clone())
}

pub(crate) fn patch_parent_id(
    out: &mut Map<String, Value>,
    values: &Value,
    candidates: &[&MainComponent],
    current_parent: Option<&str>,
) -> Option<String> {
    if candidates.is_empty() {
        return current_parent.map(str::to_string);
    }
    let ids: Vec<String> = candidates.iter().map(|c| c.id.clone()).collect();
    let default_id = candidates
        .iter()
        .find(|c| c.kind == "shell")
        .or_else(|| candidates.first())
        .map(|c| c.id.clone())
        .unwrap_or_default();

    let picked = picked_parent_id(values, candidates);
    let mut patch = Map::new();
    patch.insert("choices".into(), json!(ids));
    patch.insert("default".into(), json!(default_id));
    if let Some(ref pid) = picked {
        patch.insert("value".into(), json!(pid));
        patch.insert(
            "hint".into(),
            json!(format!("已按 3D 视口拾取自动锁定父构件 {pid}")),
        );
    } else {
        if current_parent.is_none() {
            patch.insert("value".into(), json!(default_id));
        }
        patch.insert(
            "hint".into(),
            json!(format!("可选父构件：{}", ids.join(" / "))),
        );
    }
    out.insert("parent_id".into(), Value::Object(patch));

    picked
        .or_else(|| current_parent.map(str::to_string))
        .or(if default_id.is_empty() {
            None
        } else {
            Some(default_id)
        })
}

pub(crate) fn prefill_str(out: &mut Map<String, Value>, values: &Value, key: &str, saved: &str) {
    if saved.trim().is_empty() {
        return;
    }
    let mut patch = Map::new();
    patch.insert("default".into(), json!(saved));
    if str_val(values, key).is_none() {
        patch.insert("value".into(), json!(saved));
    }
    out.insert(key.into(), Value::Object(patch));
}

pub(crate) fn prefill_f64(
    out: &mut Map<String, Value>,
    values: &Value,
    key: &str,
    saved: Option<f64>,
) {
    let Some(v) = saved else {
        return;
    };
    let mut patch = Map::new();
    patch.insert("default".into(), json!(v));
    if num_val(values, key).is_none() {
        patch.insert("value".into(), json!(v));
    }
    out.insert(key.into(), Value::Object(patch));
}

pub(crate) fn prefill_bool(
    out: &mut Map<String, Value>,
    values: &Value,
    key: &str,
    saved: Option<bool>,
) {
    let Some(b) = saved else {
        return;
    };
    let mut patch = Map::new();
    patch.insert("default".into(), json!(b));
    if bool_val(values, key).is_none() {
        patch.insert("value".into(), json!(b));
    }
    out.insert(key.into(), Value::Object(patch));
}
