//! B-Rep 实测与参数化工程量（质量 / 容积 / 面积 / 质心）及质量图表聚合。

use super::tree::live_component_names;
use super::{num, round2};
use crate::catalog;
use crate::craft::plugin::ui::Datum;
use crate::mass;
use crate::schema::Document;
use crate::store;
use crate::topology;
use serde_json::json;
use std::collections::{HashMap, HashSet};

/// 单个实体的宿主 `inspect.measure` 真实几何测量结果。
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct MeasuredBody {
    pub(super) volume_mm3: f64,
    pub(super) surface_area_mm2: f64,
    pub(super) centroid_mm: Option<[f64; 3]>,
}

/// 基于参数化几何 + 宿主 `inspect.measure` 实测混合计算的工程量。
#[derive(Debug, Default, PartialEq)]
pub(super) struct EngineeringMetrics {
    pub(super) total_length_mm: f64,
    pub(super) volume_m3: f64,
    pub(super) inner_area_m2: f64,
    pub(super) metal_kg: f64,
    pub(super) measured_bodies: usize,
    pub(super) total_bodies: usize,
    pub(super) cg_mm: Option<[f64; 3]>,
}

pub(super) fn parse_measure_reply(
    requested: &[String],
    reply: &serde_json::Value,
) -> HashMap<String, MeasuredBody> {
    let mut out = HashMap::new();
    let Some(arr) = reply.get("bodies").and_then(|v| v.as_array()) else {
        return out;
    };
    for (idx, item) in arr.iter().enumerate() {
        let key = item
            .get("name")
            .or_else(|| item.get("body"))
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .or_else(|| requested.get(idx).cloned());
        let Some(name) = key else {
            continue;
        };
        let volume_mm3 = item
            .get("volume_mm3")
            .or_else(|| item.get("volume"))
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        if volume_mm3 <= 0.0 {
            continue;
        }
        let surface_area_mm2 = item
            .get("surface_area_mm2")
            .or_else(|| item.get("surface_area"))
            .or_else(|| item.get("area"))
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let centroid_mm = item
            .get("centroid")
            .or_else(|| item.get("center_of_mass"))
            .and_then(|v| v.as_array())
            .and_then(|a| {
                if a.len() >= 3 {
                    Some([a[0].as_f64()?, a[1].as_f64()?, a[2].as_f64()?])
                } else {
                    None
                }
            });
        out.insert(
            name,
            MeasuredBody {
                volume_mm3,
                surface_area_mm2,
                centroid_mm,
            },
        );
    }
    out
}

/// 单次批量调用宿主 `inspect.measure` 获取受管实体的真实 B-Rep 体积、表面积与质心。
pub(super) fn measure_live_bodies(
    doc: &Document,
    live: Option<&HashSet<String>>,
) -> HashMap<String, MeasuredBody> {
    const MEASURE_CAP: usize = 128;
    let Some(a) = doc.assembly() else {
        return HashMap::new();
    };
    let mut bodies: Vec<String> = Vec::new();
    for c in &a.main_components {
        if bodies.len() >= MEASURE_CAP {
            break;
        }
        if let Some(live_set) = live {
            if !c.component.is_empty() && !live_set.contains(&c.component) {
                continue;
            }
        }
        if let Some(b) = c
            .params
            .get("body")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
        {
            bodies.push(b.to_string());
        }
    }
    for t in &a.attachments {
        if bodies.len() >= MEASURE_CAP {
            break;
        }
        if let Some(live_set) = live {
            if let Some(comp) = t.component.as_deref().filter(|s| !s.is_empty()) {
                if !live_set.contains(comp) {
                    continue;
                }
            }
        }
        if let Some(b) = t
            .params
            .get("body")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
        {
            bodies.push(b.to_string());
        }
    }
    if bodies.is_empty() {
        return HashMap::new();
    }
    match store::cmd("inspect.measure", json!({ "bodies": bodies })) {
        Ok(reply) => parse_measure_reply(&bodies, &reply),
        Err(_) => HashMap::new(),
    }
}

/// 供 `pv-selfcheck` 返回的真实几何量化核对摘要（B-Rep 实测 vs 参数化估算）。
pub fn measure_summary(doc: &Document) -> Option<serde_json::Value> {
    let live = live_component_names();
    let measured = measure_live_bodies(doc, live.as_ref());
    if measured.is_empty() {
        return None;
    }
    let param_m = estimate_metrics(doc);
    let real_m = estimate_metrics_with_measured(doc, &measured);
    let total_area_m2: f64 = measured.values().map(|b| b.surface_area_mm2).sum::<f64>() * 1e-6;
    let delta_pct = if param_m.metal_kg > 1e-6 {
        Some(round2(
            (real_m.metal_kg - param_m.metal_kg) / param_m.metal_kg * 100.0,
        ))
    } else {
        None
    };
    Some(json!({
        "measured_bodies": real_m.measured_bodies,
        "total_bodies": real_m.total_bodies,
        "measured_metal_kg": round2(real_m.metal_kg),
        "parametric_metal_kg": round2(param_m.metal_kg),
        "delta_pct": delta_pct,
        "surface_area_m2": round2(total_area_m2),
        "cg_mm": real_m.cg_mm.map(|c| [round2(c[0]), round2(c[1]), round2(c[2])]),
    }))
}

/// 返回设备当前几何内容积（m³），供 `pv-tech-spec` 按 TSG 21-2016 图 A-1/A-2 自动划类使用。
pub fn vessel_volume_m3(doc: &Document) -> f64 {
    estimate_metrics(doc).volume_m3
}

pub(super) fn estimate_metrics(doc: &Document) -> EngineeringMetrics {
    estimate_metrics_with_measured(doc, &HashMap::new())
}

pub(super) fn estimate_metrics_with_measured(
    doc: &Document,
    measured: &HashMap<String, MeasuredBody>,
) -> EngineeringMetrics {
    let Some(a) = doc.assembly() else {
        return EngineeringMetrics::default();
    };
    let mut m = EngineeringMetrics::default();
    let mut cg_weighted = [0.0_f64; 3];
    let mut cg_mass = 0.0_f64;
    let mut record_mass =
        |body: Option<&str>, rho: f64, param_kg: f64, m: &mut EngineeringMetrics| {
            if body.is_some() {
                m.total_bodies += 1;
            }
            if let Some(mb) = body.and_then(|b| measured.get(b)) {
                let real_kg = mb.volume_mm3 * 1e-9 * rho;
                m.metal_kg += real_kg;
                m.measured_bodies += 1;
                if let Some(c) = mb.centroid_mm {
                    cg_weighted[0] += c[0] * real_kg;
                    cg_weighted[1] += c[1] * real_kg;
                    cg_weighted[2] += c[2] * real_kg;
                    cg_mass += real_kg;
                }
            } else {
                m.metal_kg += param_kg;
            }
        };
    if let Ok(slots) = topology::layout(&a.main_components) {
        if let (Some(first), Some(last)) = (
            slots.iter().map(|s| s.start_mm).reduce(f64::min),
            slots.iter().map(|s| s.end_mm()).reduce(f64::max),
        ) {
            m.total_length_mm = (last - first).max(0.0);
        }
    }

    for c in &a.main_components {
        let rho = catalog::density_kg_m3(
            c.params
                .get("material")
                .and_then(|v| v.as_str())
                .unwrap_or("Q345R"),
        );
        let body = c
            .params
            .get("body")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty());
        let geo = mass::main_component_metrics(c);
        m.volume_m3 += geo.volume_m3;
        m.inner_area_m2 += geo.inner_area_m2;
        record_mass(body, rho, geo.metal_kg, &mut m);
    }

    for att in &a.attachments {
        let rho = catalog::density_kg_m3(
            att.params
                .get("material")
                .and_then(|v| v.as_str())
                .unwrap_or("Q345R"),
        );
        let body = att
            .params
            .get("body")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty());
        let param_kg = mass::attachment_mass_kg(att);
        record_mass(body, rho, param_kg, &mut m);
    }

    if cg_mass > 1e-9 {
        m.cg_mm = Some([
            cg_weighted[0] / cg_mass,
            cg_weighted[1] / cg_mass,
            cg_weighted[2] / cg_mass,
        ]);
    }
    m
}

/// 按六大工程类别汇总设备质量并写入 `/chart/mass/x` 与 `/chart/mass/y`（与 `estimate_metrics_with_measured` 同源）。
/// 类别编号：1 筒节 · 2 封头/锥段 · 3 管口/人孔/法兰 · 4 支座/加强圈 · 5 管束/盘管 · 6 内件/附件。
fn mass_bucket_index(kind: &str) -> usize {
    match kind {
        "shell" => 0,
        "elliptical_head" | "spherical_head" | "dished_head" | "flat_head" | "cone" => 1,
        "nozzle_manhole" | "repad" | "vessel_flange" => 2,
        "saddle" | "vertical_support" | "stiffener_ring" => 3,
        "tube_bundle" | "heating_coil" => 4,
        _ => 5,
    }
}

pub(super) fn push_mass_chart(
    doc: &Document,
    measured: &HashMap<String, MeasuredBody>,
    data: &mut Vec<Datum>,
) {
    let mut buckets = [0.0_f64; 6];
    if let Some(a) = doc.assembly() {
        for c in &a.main_components {
            let rho = catalog::density_kg_m3(
                c.params
                    .get("material")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Q345R"),
            );
            let body = c
                .params
                .get("body")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty());
            let kg = body
                .and_then(|b| measured.get(b))
                .map(|mb| mb.volume_mm3 * 1e-9 * rho)
                .unwrap_or_else(|| mass::main_component_metrics(c).metal_kg);
            buckets[mass_bucket_index(&c.kind)] += kg;
        }
        for att in &a.attachments {
            let rho = catalog::density_kg_m3(
                att.params
                    .get("material")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Q345R"),
            );
            let body = att
                .params
                .get("body")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty());
            let kg = body
                .and_then(|b| measured.get(b))
                .map(|mb| mb.volume_mm3 * 1e-9 * rho)
                .unwrap_or_else(|| mass::attachment_mass_kg(att));
            buckets[mass_bucket_index(&att.kind)] += kg;
        }
    }
    for (idx, kg) in buckets.iter().enumerate() {
        data.push(num(format!("/chart/mass/x/{idx}"), (idx + 1) as f64));
        data.push(num(format!("/chart/mass/y/{idx}"), round2(*kg)));
    }
}
