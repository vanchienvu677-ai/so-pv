//! B-Rep 实测与参数化工程量（质量 / 容积 / 面积 / 质心）及质量图表聚合。

use super::tree::live_component_names;
use super::{num, round2};
use crate::catalog;
use crate::craft::plugin::ui::Datum;
use crate::mass;
use crate::schema::{Attachment, Document};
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
    /// 纯参数化估算质量（无论是否实测都按 `mass.rs` 累加），供面板凭证对比实测质量时复用，避免再估一遍。
    pub(super) parametric_metal_kg: f64,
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
            .or_else(|| item.get("area_mm2"))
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

/// 收集组件或附件上受管的全部实体名（主实体 `body` + 多实体子件 `sub_bodies`，去重保序）。
fn item_body_names(params: &serde_json::Map<String, serde_json::Value>) -> Vec<&str> {
    let mut out: Vec<&str> = Vec::new();
    if let Some(b) = params
        .get("body")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
    {
        out.push(b);
    }
    if let Some(arr) = params.get("sub_bodies").and_then(|v| v.as_array()) {
        for s in arr.iter().filter_map(|v| v.as_str()).filter(|s| !s.is_empty()) {
            if !out.contains(&s) {
                out.push(s);
            }
        }
    }
    out
}

/// 自动刷新时允许做 B-Rep 全量实测的受管实体上限（与单批 `inspect.measure` 大小一致）。
/// 超过这个数量说明实测要拆多批，提交后自动刷新改走参数化快速刷新，手动「刷新」再实测。
pub(super) const AUTO_MEASURE_BODY_LIMIT: usize = 128;

/// 粗略统计受管实体数量（按 `params` 里的 `body` / `sub_bodies` 字段，不访问宿主）。
pub(super) fn managed_body_count(doc: &Document) -> usize {
    let Some(a) = doc.assembly() else {
        return 0;
    };
    a.main_components
        .iter()
        .map(|c| item_body_names(&c.params).len())
        .chain(a.attachments.iter().map(|t| item_body_names(&t.params).len()))
        .sum()
}

/// 分批调用宿主 `inspect.measure` 获取受管实体（含管束等 `sub_bodies`）的真实 B-Rep 体积、表面积与质心，
/// 同时返回是否因超出单次上限（2048 个实体）而发生截断。
pub(super) fn measure_live_bodies_with_status(
    doc: &Document,
    live: Option<&HashSet<String>>,
) -> (HashMap<String, MeasuredBody>, bool) {
    const MEASURE_CHUNK: usize = 128;
    const MEASURE_MAX_TOTAL: usize = 2048;
    let Some(a) = doc.assembly() else {
        return (HashMap::new(), false);
    };
    let mut bodies: Vec<String> = Vec::new();
    let mut truncated = false;
    for c in &a.main_components {
        if let Some(live_set) = live {
            if !c.component.is_empty() && !live_set.contains(&c.component) {
                continue;
            }
        }
        for b in item_body_names(&c.params) {
            if bodies.len() >= MEASURE_MAX_TOTAL {
                truncated = true;
                break;
            }
            bodies.push(b.to_string());
        }
        if truncated {
            break;
        }
    }
    if !truncated {
        for t in &a.attachments {
            if let Some(live_set) = live {
                if let Some(comp) = t.component.as_deref().filter(|s| !s.is_empty()) {
                    if !live_set.contains(comp) {
                        continue;
                    }
                }
            }
            for b in item_body_names(&t.params) {
                if bodies.len() >= MEASURE_MAX_TOTAL {
                    truncated = true;
                    break;
                }
                bodies.push(b.to_string());
            }
            if truncated {
                break;
            }
        }
    }
    if bodies.is_empty() {
        return (HashMap::new(), false);
    }
    let mut out = HashMap::new();
    for chunk in bodies.chunks(MEASURE_CHUNK) {
        let req: Vec<String> = chunk.to_vec();
        if let Ok(reply) = store::cmd("inspect.measure", json!({ "bodies": req })) {
            out.extend(parse_measure_reply(&req, &reply));
        }
    }
    (out, truncated)
}

/// 分批调用宿主 `inspect.measure` 获取受管实体的真实 B-Rep 体积、表面积与质心。
pub(super) fn measure_live_bodies(
    doc: &Document,
    live: Option<&HashSet<String>>,
) -> HashMap<String, MeasuredBody> {
    measure_live_bodies_with_status(doc, live).0
}

/// 逐件生成实测 vs 参数化重量核对明细，并筛出单件偏差超限（>8%）或漏测实体的异常项。
fn build_per_item_audit(
    doc: &Document,
    measured: &HashMap<String, MeasuredBody>,
    truncated: bool,
) -> (Vec<serde_json::Value>, Vec<serde_json::Value>) {
    const DELTA_WARN_PCT: f64 = 8.0;
    let mut items = Vec::new();
    let mut anomalies = Vec::new();
    let Some(a) = doc.assembly() else {
        return (items, anomalies);
    };
    let mut audit_one = |id: &str, kind: &str, bodies: &[&str], rho: f64, param_kg: f64| {
        let mut meas_kg = 0.0_f64;
        let mut area_mm2 = 0.0_f64;
        let mut hit = 0usize;
        for b in bodies {
            if let Some(mb) = measured.get(*b) {
                meas_kg += mb.volume_mm3 * 1e-9 * rho;
                area_mm2 += mb.surface_area_mm2;
                hit += 1;
            }
        }
        let all_measured = !bodies.is_empty() && hit == bodies.len();
        let item_truncated = truncated && !bodies.is_empty() && hit < bodies.len();
        let delta_pct = if all_measured && param_kg > 1e-6 {
            Some(round2((meas_kg - param_kg) / param_kg * 100.0))
        } else {
            None
        };
        let mut row = json!({
            "id": id,
            "kind": kind,
            "measured_bodies": hit,
            "expected_bodies": bodies.len(),
            "measured_kg": round2(meas_kg),
            "parametric_kg": round2(param_kg),
            "delta_pct": delta_pct,
            "surface_area_m2": round2(area_mm2 * 1e-6),
        });
        if item_truncated {
            if let Some(obj) = row.as_object_mut() {
                obj.insert("truncated".into(), json!(true));
            }
        }
        let missing_bodies = !item_truncated && hit < bodies.len();
        let high_delta = delta_pct.is_some_and(|d| d.abs() > DELTA_WARN_PCT && param_kg >= 1.0);
        if missing_bodies || high_delta {
            anomalies.push(row.clone());
        }
        items.push(row);
    };

    for c in &a.main_components {
        let rho = catalog::density_kg_m3(
            c.params
                .get("material")
                .and_then(|v| v.as_str())
                .unwrap_or("Q345R"),
        );
        let bodies = item_body_names(&c.params);
        let param_kg = mass::main_component_metrics(c).metal_kg;
        audit_one(&c.id, &c.kind, &bodies, rho, param_kg);
    }
    for att in &a.attachments {
        let rho = attachment_density_kg_m3(att);
        let bodies = item_body_names(&att.params);
        let param_kg = mass::attachment_mass_kg(att);
        audit_one(&att.id, &att.kind, &bodies, rho, param_kg);
    }
    (items, anomalies)
}

/// 供 `pv-selfcheck` 返回的真实几何量化核对摘要（总览 + 逐件实测 vs 参数化 + 异常告警）。
pub fn measure_summary(doc: &Document) -> Option<serde_json::Value> {
    let live = live_component_names();
    let (measured, truncated) = measure_live_bodies_with_status(doc, live.as_ref());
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
    let (per_item, anomalies) = build_per_item_audit(doc, &measured, truncated);
    Some(json!({
        "measured_bodies": real_m.measured_bodies,
        "total_bodies": real_m.total_bodies,
        "truncated": truncated,
        "measured_metal_kg": round2(real_m.metal_kg),
        "parametric_metal_kg": round2(param_m.metal_kg),
        "delta_pct": delta_pct,
        "surface_area_m2": round2(total_area_m2),
        "cg_mm": real_m.cg_mm.map(|c| [round2(c[0]), round2(c[1]), round2(c[2])]),
        "per_item": per_item,
        "anomalies": anomalies,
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
        |bodies: &[&str], rho: f64, param_kg: f64, m: &mut EngineeringMetrics| {
            m.total_bodies += bodies.len();
            let mut item_kg = 0.0_f64;
            let mut item_cg = [0.0_f64; 3];
            let mut item_cg_mass = 0.0_f64;
            let mut hit_count = 0usize;
            for b in bodies {
                if let Some(mb) = measured.get(*b) {
                    let real_kg = mb.volume_mm3 * 1e-9 * rho;
                    item_kg += real_kg;
                    hit_count += 1;
                    if let Some(c) = mb.centroid_mm {
                        item_cg[0] += c[0] * real_kg;
                        item_cg[1] += c[1] * real_kg;
                        item_cg[2] += c[2] * real_kg;
                        item_cg_mass += real_kg;
                    }
                }
            }
            m.measured_bodies += hit_count;
            m.parametric_metal_kg += param_kg;
            // 只有当该构件下所有受管实体都被完整实测时才采用 B-Rep 实测重量，
            // 防止超 2048 实体截断时把已测半数当全件总重导致严重低估。
            if !bodies.is_empty() && hit_count == bodies.len() {
                m.metal_kg += item_kg;
                cg_weighted[0] += item_cg[0];
                cg_weighted[1] += item_cg[1];
                cg_weighted[2] += item_cg[2];
                cg_mass += item_cg_mass;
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
        let bodies = item_body_names(&c.params);
        let geo = mass::main_component_metrics(c);
        m.volume_m3 += geo.volume_m3;
        m.inner_area_m2 += geo.inner_area_m2;
        record_mass(&bodies, rho, geo.metal_kg, &mut m);
    }

    for att in &a.attachments {
        let rho = attachment_density_kg_m3(att);
        let bodies = item_body_names(&att.params);
        let param_kg = mass::attachment_mass_kg(att);
        record_mass(&bodies, rho, param_kg, &mut m);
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
/// 解析附属件用于 B-Rep 实测质量换算的材料密度（kg/m³）：
/// 防腐衬里（如 IIR/NR/CR/PTFE/PO）优先查衬里密度，避免按基体碳钢 7850 kg/m³ 放大 6 倍。
fn attachment_density_kg_m3(att: &Attachment) -> f64 {
    let is_lining = att.kind == "lining"
        || att.params.get("internal_type").and_then(|v| v.as_str()) == Some("lining");
    if is_lining {
        if let Some(code) = att
            .params
            .get("lining_code")
            .or_else(|| att.params.get("lining_material"))
            .or_else(|| att.params.get("material"))
            .and_then(|v| v.as_str())
        {
            if let Some(lin) = crate::standards::data::materials_data::lookup_lining(code)
                .or_else(|| catalog::lining_spec(code))
            {
                return lin.density_kg_m3;
            }
        }
    }
    catalog::density_kg_m3(
        att.params
            .get("material")
            .and_then(|v| v.as_str())
            .unwrap_or("Q345R"),
    )
}

fn mass_bucket_index(kind: &str) -> usize {
    match kind {
        "shell" => 0,
        "elliptical_head" | "spherical_head" | "dished_head" | "flat_head" | "cone" => 1,
        "nozzle_manhole" | "repad" | "vessel_flange" => 2,
        "saddle" | "vertical_support" | "stiffener_ring" => 3,
        "tube_bundle" | "heating_coil" | "agitator" => 4,
        _ => 5,
    }
}

pub(super) fn push_mass_chart(
    doc: &Document,
    measured: &HashMap<String, MeasuredBody>,
    data: &mut Vec<Datum>,
) {
    let mut buckets = [0.0_f64; 6];
    let sum_measured = |bodies: &[&str], rho: f64| -> Option<f64> {
        if bodies.is_empty() {
            return None;
        }
        let mut total = 0.0;
        let mut hit = 0usize;
        for b in bodies {
            if let Some(mb) = measured.get(*b) {
                total += mb.volume_mm3 * 1e-9 * rho;
                hit += 1;
            }
        }
        (hit == bodies.len()).then_some(total)
    };
    if let Some(a) = doc.assembly() {
        for c in &a.main_components {
            let rho = catalog::density_kg_m3(
                c.params
                    .get("material")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Q345R"),
            );
            let bodies = item_body_names(&c.params);
            let kg = sum_measured(&bodies, rho)
                .unwrap_or_else(|| mass::main_component_metrics(c).metal_kg);
            buckets[mass_bucket_index(&c.kind)] += kg;
        }
        for att in &a.attachments {
            let rho = attachment_density_kg_m3(att);
            let bodies = item_body_names(&att.params);
            let kg = sum_measured(&bodies, rho).unwrap_or_else(|| mass::attachment_mass_kg(att));
            buckets[mass_bucket_index(&att.kind)] += kg;
        }
    }
    let labels = [
        "1 筒节",
        "2 封头/锥段",
        "3 管口/人孔/法兰",
        "4 支座/加强圈",
        "5 管束/盘管",
        "6 内件/附件",
    ];
    let total_kg: f64 = buckets.iter().sum();
    for (idx, kg) in buckets.iter().enumerate() {
        let ratio = if total_kg > 1e-6 {
            round2(*kg / total_kg * 100.0)
        } else {
            0.0
        };
        data.push(num(format!("/chart/mass/x/{idx}"), (idx + 1) as f64));
        data.push(num(format!("/chart/mass/y/{idx}"), round2(*kg)));
        data.push(super::text(
            format!("/chart/mass_rows/{idx}/id"),
            format!("mb_{idx}"),
        ));
        data.push(super::text(
            format!("/chart/mass_rows/{idx}/part"),
            labels[idx],
        ));
        data.push(num(format!("/chart/mass_rows/{idx}/mass_kg"), round2(*kg)));
        data.push(num(format!("/chart/mass_rows/{idx}/ratio"), ratio));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::Attachment;
    use serde_json::Map;

    #[test]
    fn metrics_counts_and_sums_attachment_sub_bodies() {
        let mut doc = Document::default();
        doc.assembly_mut().attachments.push(Attachment {
            id: "tube_bundle_1".into(),
            kind: "tube_bundle".into(),
            parent_id: Some("shell_1".into()),
            component: Some("TUBE_BUNDLE_DN600".into()),
            params: json!({
                "material": "S30408",
                "body": "tb_ts_l",
                "sub_bodies": ["tb_ts_r", "tb_t_0", "tb_t_1"],
                "total_mass_kg": 100.0
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        let mut measured = HashMap::new();
        for name in ["tb_ts_l", "tb_ts_r", "tb_t_0", "tb_t_1"] {
            measured.insert(
                name.to_string(),
                MeasuredBody {
                    volume_mm3: 1_000_000.0,
                    surface_area_mm2: 10_000.0,
                    centroid_mm: Some([100.0, 0.0, 0.0]),
                },
            );
        }
        let m = estimate_metrics_with_measured(&doc, &measured);
        assert_eq!(m.total_bodies, 4);
        assert_eq!(m.measured_bodies, 4);
        let rho = catalog::density_kg_m3("S30408");
        assert!((m.metal_kg - 4.0 * 1e-3 * rho).abs() < 1e-6);
    }

    #[test]
    fn parse_measure_reply_accepts_host_area_mm2_field() {
        let reply = json!({
            "bodies": [
                {
                    "name": "shell_1",
                    "volume_mm3": 1_500_000.0,
                    "area_mm2": 250_000.0,
                    "centroid": [500.0, 0.0, 0.0]
                }
            ]
        });
        let parsed = parse_measure_reply(&["shell_1".into()], &reply);
        let body = parsed.get("shell_1").expect("shell_1 should be parsed");
        assert!((body.volume_mm3 - 1_500_000.0).abs() < 1e-6);
        assert!((body.surface_area_mm2 - 250_000.0).abs() < 1e-6);
    }

    #[test]
    fn per_item_audit_flags_single_part_delta_even_when_total_looks_close() {
        let mut doc = Document::default();
        doc.assembly_mut().attachments.push(Attachment {
            id: "tube_bundle_1".into(),
            kind: "tube_bundle".into(),
            parent_id: Some("shell_1".into()),
            component: Some("TB_DN600".into()),
            params: json!({
                "material": "Q345R",
                "body": "tb_body",
                "total_mass_kg": 100.0
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        let mut measured = HashMap::new();
        // 实测体积对应约 120 kg（相对 100 kg 偏差 +20% > 8%，必须进入 anomalies）
        measured.insert(
            "tb_body".to_string(),
            MeasuredBody {
                volume_mm3: 120.0 / 7850.0 * 1e9,
                surface_area_mm2: 500_000.0,
                centroid_mm: None,
            },
        );
        let (items, anomalies) = build_per_item_audit(&doc, &measured, false);
        assert_eq!(items.len(), 1);
        assert_eq!(anomalies.len(), 1);
        assert_eq!(anomalies[0]["id"], "tube_bundle_1");
    }

    #[test]
    fn partial_measured_multi_body_falls_back_to_parametric_mass() {
        let mut doc = Document::default();
        doc.assembly_mut().attachments.push(Attachment {
            id: "tube_bundle_1".into(),
            kind: "tube_bundle".into(),
            parent_id: Some("shell_1".into()),
            component: Some("TB_DN2400".into()),
            params: json!({
                "material": "S30408",
                "body": "tb_ts_l",
                "sub_bodies": ["tb_ts_r", "tb_t_0", "tb_t_1"],
                "total_mass_kg": 800.0
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        // 仅测到 4 个实体中的 2 个（模拟超 2048 截断）
        let mut measured = HashMap::new();
        for name in ["tb_ts_l", "tb_ts_r"] {
            measured.insert(
                name.to_string(),
                MeasuredBody {
                    volume_mm3: 1_000_000.0,
                    surface_area_mm2: 10_000.0,
                    centroid_mm: Some([100.0, 0.0, 0.0]),
                },
            );
        }
        let m = estimate_metrics_with_measured(&doc, &measured);
        assert_eq!(m.total_bodies, 4);
        assert_eq!(m.measured_bodies, 2);
        // 必须回退到完整参数化 800 kg，而不是只按 2 个实体算 ~15.86 kg
        assert!((m.metal_kg - 800.0).abs() < 1e-6);

        let (items, anomalies) = build_per_item_audit(&doc, &measured, true);
        assert_eq!(items[0]["truncated"], json!(true));
        assert!(anomalies.is_empty(), "被截断时不应误报缺体异常");
    }

    #[test]
    fn lining_attachment_uses_rubber_density_not_steel() {
        let att = Attachment {
            id: "lining_1".into(),
            kind: "lining".into(),
            parent_id: Some("shell_1".into()),
            component: Some("LINING_IIR".into()),
            params: json!({
                "lining_code": "IIR",
                "material": "Q345R",
                "body": "lining_body",
                "mass_kg": 120.0
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        };
        let rho = attachment_density_kg_m3(&att);
        assert!((rho - 1200.0).abs() < 150.0, "衬胶应按丁基橡胶密度而非碳钢 7850: {rho}");
    }
}
