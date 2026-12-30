//! 人工建模收编（pv-adopt）：识别 → 确认 → 混编共存。
//!
//! 现实中大量设备是工程师在 SolidCraft 里手工建模的（圆柱拉伸、手工命名、
//! 手工摆放、无插件数据）。本模块从纯几何反推压力容器参数：
//! - 识别（`pv-adopt`，只读）：`model.faces` 圆柱/平面/回转面特征 + `inspect.measure`
//!   包络，反推筒节/封头/管口候选与置信度；识别不出的一律标 unmanaged，绝不猜。
//! - 确认（`pv-adopt-confirm`，写存储）：用户逐项确认后的清单写入 Schema v2；
//!   未确认的人工件保持 unmanaged，插件所有移动/重排/删除都不碰它们。
//!
//! 分类口径（实机标定，SolidCraft 0.53.0）：
//! - 筒节：同轴圆柱对（外径−内径=壁厚）+ 两端垂直平面端盖；
//! - EHA 封头：回转样条面 + 短直边同轴圆柱对 + 端部环形平面；
//! - 管口：小半径同轴圆柱族，法兰盘与螺栓孔是强信号；
//! - 其余（实心块、异形件）：unmanaged。

use crate::catalog;
use crate::core::pipeline::check_cancelled;
use crate::craft::plugin::control;
use crate::error::{failed, invalid};
use crate::schema::{Attachment, MainComponent};
use crate::store;
use crate::topology;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::collections::HashSet;


mod classify;
mod confirm;

pub use classify::classify;
use classify::*;
pub use confirm::confirm;
#[cfg(test)]
use confirm::{nearest_angle, tag_from_name};

/// 单次扫描最多分析的实体数（每件约 2 次宿主调用，host_calls 上限 256）。
const SCAN_BODY_CAP: usize = 96;

/// `pv-adopt` 循环前预留宿主调用余量，避免大型装配扫描撞顶 256。
const ADOPT_HOST_RESERVE: u32 = 16;

/// 冲突扫描最多检查的未纳管实体数。
const CONFLICT_SCAN_CAP: usize = 30;

// ---------- 宿主面数据 ----------


#[derive(Debug, Clone)]
struct LiveComp {
    name: String,
    bodies: Vec<String>,
}


fn live_components() -> Result<Vec<LiveComp>, crate::craft::plugin::types::PluginError> {
    let reply = store::cmd("component.list", json!({ "compact": true, "bodies": true }))?;
    let empty: Vec<Value> = Vec::new();
    let mut out = Vec::new();
    for item in reply
        .get("components")
        .and_then(|v| v.as_array())
        .map(|a| a.as_slice())
        .unwrap_or(&empty)
    {
        // 根组件（parent 为 null）不参与收编。
        if item.get("parent").map(|p| p.is_null()).unwrap_or(true) {
            continue;
        }
        let name = item
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let bodies: Vec<String> = item
            .get("bodies")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|b| b.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        if name.is_empty() || bodies.is_empty() {
            continue;
        }
        out.push(LiveComp { name, bodies });
    }
    Ok(out)
}


/// 受管标识：组件名与实体名集合（收编幂等与 unmanaged 划分的依据）。
fn managed_ids(doc: &crate::schema::Document) -> (HashSet<String>, HashSet<String>) {
    let mut names = HashSet::new();
    let mut bodies = HashSet::new();
    let Some(a) = doc.assembly() else {
        return (names, bodies);
    };
    for c in &a.main_components {
        if !c.component.is_empty() {
            names.insert(c.component.clone());
        }
        if let Some(b) = c.params.get("body").and_then(|v| v.as_str()) {
            bodies.insert(b.to_string());
        }
    }
    for t in &a.attachments {
        if let Some(comp) = &t.component {
            if !comp.is_empty() {
                names.insert(comp.clone());
            }
        }
        if let Some(b) = t.params.get("body").and_then(|v| v.as_str()) {
            bodies.insert(b.to_string());
        }
    }
    (names, bodies)
}


/// 分批调用宿主 `inspect.measure`，按实体名返回单件测量结果；单批 128 个实体。
fn measure_bodies_batched(bodies: &[String]) -> HashMap<String, Value> {
    const MEASURE_CHUNK: usize = 128;
    let mut out = HashMap::new();
    for chunk in bodies.chunks(MEASURE_CHUNK) {
        let req: Vec<String> = chunk.to_vec();
        if let Ok(reply) = store::cmd("inspect.measure", json!({ "bodies": req })) {
            if let Some(arr) = reply.get("bodies").and_then(Value::as_array) {
                for (idx, item) in arr.iter().enumerate() {
                    let key = item
                        .get("name")
                        .or_else(|| item.get("body"))
                        .and_then(Value::as_str)
                        .map(str::to_string)
                        .or_else(|| req.get(idx).cloned());
                    if let Some(name) = key {
                        out.insert(name, item.clone());
                    }
                }
            }
        }
    }
    out
}


pub fn scan() -> Result<Value, crate::craft::plugin::types::PluginError> {
    let (managed_names, managed_bodies) = store::with_document(|doc| {
        doc.map(managed_ids).unwrap_or_default()
    })
    .unwrap_or_default();
    let live = live_components()?;

    let available_calls = store::effective_host_call_limit()
        .saturating_sub(store::host_calls_used() + ADOPT_HOST_RESERVE);
    // 预留 1 次批量 inspect.measure 调用（<=96 个实体只需一批）。
    let max_bodies = SCAN_BODY_CAP.min(available_calls.saturating_sub(1) as usize);

    let mut targets: Vec<(String, String)> = Vec::new();
    let mut managed_skipped = 0usize;
    let mut truncated = false;
    for comp in &live {
        if targets.len() >= max_bodies {
            truncated = true;
            break;
        }
        if managed_names.contains(&comp.name)
            || comp.bodies.iter().any(|b| managed_bodies.contains(b))
        {
            managed_skipped += comp.bodies.len();
            continue;
        }
        for body in &comp.bodies {
            if targets.len() >= max_bodies {
                truncated = true;
                break;
            }
            targets.push((comp.name.clone(), body.clone()));
        }
        if truncated {
            break;
        }
    }

    let body_names: Vec<String> = targets.iter().map(|(_, b)| b.clone()).collect();
    let measured = measure_bodies_batched(&body_names);
    let mut candidates: Vec<Value> = Vec::new();
    let mut unmanaged: Vec<Value> = Vec::new();
    let mut scanned = 0usize;

    for (comp_name, body) in &targets {
        let faces_reply = store::cmd("model.faces", json!({ "body": body }))?;
        let measure = measured.get(body);
        let bbox: Option<[f64; 6]> = measure.and_then(|m| {
            let min = vec3(m.get("bbox").and_then(|b| b.get("min")));
            let max = vec3(m.get("bbox").and_then(|b| b.get("max")));
            min.zip(max)
                .map(|(a, b)| [a[0], a[1], a[2], b[0], b[1], b[2]])
        });
        scanned += 1;
        match classify(&faces_reply, bbox, comp_name) {
            Some(g) => {
                candidates.push(json!({
                    "component": comp_name,
                    "body": body,
                    "kind": g.kind,
                    "confidence": (g.confidence * 100.0).round() / 100.0,
                    "params": g.params,
                    "missing": g.missing,
                    "signals": g.signals,
                    "center_mm": g.center,
                }));
            }
            None => {
                let parsed = parse_faces(&faces_reply);
                let kinds: Vec<&str> = parsed.iter().map(|f| f.surface.as_str()).collect();
                unmanaged.push(json!({
                    "component": comp_name,
                    "body": body,
                    "surface_kinds": kinds,
                }));
            }
        }
    }

    Ok(json!({
        "ok": true,
        "scanned": scanned,
        "managed_skipped_bodies": managed_skipped,
        "candidates": candidates,
        "unmanaged": unmanaged,
        "truncated": truncated,
        "note": if truncated {
            "实体较多，本次仅扫描前 96 件；请分批收编后再跑一次"
        } else {
            "识别为只读分析，未写入任何数据；如需纳管请将 action 切换为 confirm 并提交"
        },
    }))
}


/// `pv-adopt` 统一调度入口（兼容桌面端单入口合并）：
/// `action == "confirm"`（或传入非空 `items`）走收编落库，默认 `"scan"` 走只读扫描。
pub fn dispatch(raw: &Value) -> Result<Value, crate::craft::plugin::types::PluginError> {
    let action = raw
        .get("action")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let has_items = raw
        .get("items")
        .and_then(Value::as_array)
        .map(|a| !a.is_empty())
        .unwrap_or(false);
    if action.eq_ignore_ascii_case("confirm") || has_items {
        confirm(raw)
    } else {
        scan()
    }
}

// ---------- 确认入口（pv-adopt-confirm，写存储） ----------


/// 与受管串联包络轴向重叠的未纳管实体清单（卧式查 X，立式查 Z）。零写操作：只 measure，不动几何。
pub fn scan_conflicts(
    slots: &[topology::Slot],
    vertical: bool,
) -> Result<Vec<Value>, crate::craft::plugin::types::PluginError> {
    if slots.is_empty() {
        return Ok(Vec::new());
    }
    let axis_idx = if vertical { 2usize } else { 0usize };
    let bbox_key = if vertical { "bbox_z_mm" } else { "bbox_x_mm" };
    let env_key = if vertical {
        "envelope_z_mm"
    } else {
        "envelope_x_mm"
    };
    let env_start = slots
        .iter()
        .map(|s| s.start_mm)
        .fold(f64::INFINITY, f64::min);
    let env_end = slots
        .iter()
        .map(|s| s.end_mm())
        .fold(f64::NEG_INFINITY, f64::max);
    let (managed_names, managed_bodies) = store::with_document(|doc| {
        doc.map(managed_ids).unwrap_or_default()
    })
    .unwrap_or_default();
    let live = live_components()?;
    let mut targets: Vec<(String, String)> = Vec::new();
    for comp in &live {
        if targets.len() >= CONFLICT_SCAN_CAP {
            break;
        }
        if managed_names.contains(&comp.name)
            || comp.bodies.iter().any(|b| managed_bodies.contains(b))
        {
            continue;
        }
        for body in &comp.bodies {
            if targets.len() >= CONFLICT_SCAN_CAP {
                break;
            }
            targets.push((comp.name.clone(), body.clone()));
        }
    }
    let body_names: Vec<String> = targets.iter().map(|(_, b)| b.clone()).collect();
    let measured = measure_bodies_batched(&body_names);
    let mut conflicts = Vec::new();
    for (comp_name, body) in &targets {
        let Some(measure) = measured.get(body) else {
            continue;
        };
        let Some(min) = vec3(measure.get("bbox").and_then(|b| b.get("min"))) else {
            continue;
        };
        let Some(max) = vec3(measure.get("bbox").and_then(|b| b.get("max"))) else {
            continue;
        };
        if max[axis_idx] >= env_start && min[axis_idx] <= env_end {
            conflicts.push(json!({
                "component": comp_name,
                "body": body,
                bbox_key: [min[axis_idx], max[axis_idx]],
                env_key: [env_start, env_end],
                "note": "未纳管实体与受管串联包络轴向重叠；插件不处理，如需纳管请跑 pv-adopt",
            }));
        }
    }
    Ok(conflicts)
}

// ---------- 单元测试（用实机标定数据） ----------


#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn shell_faces() -> Value {
        // 实机标定：SHELL_DN2400_Body_1（Di2400 × δ14 × L4000）。
        json!({
            "faces": [
                { "surface_type": "cylinder",
                  "cylinder": { "axis": [1.0, 0.0, 0.0], "origin": [0.0, 0.0, 0.0], "radius": 1214.0 },
                  "plane_normal": null, "centroid": [2000.0, 0.0, 0.0] },
                { "surface_type": "plane", "plane_normal": [1.0, 0.0, 0.0], "centroid": [4000.0, 0.0, 0.0] },
                { "surface_type": "plane", "plane_normal": [-1.0, 0.0, 0.0], "centroid": [0.0, 0.0, 0.0] },
                { "surface_type": "cylinder",
                  "cylinder": { "axis": [1.0, 0.0, 0.0], "origin": [-10.0, 0.0, 0.0], "radius": 1200.0 },
                  "plane_normal": null, "centroid": [2000.0, 0.0, 0.0] }
            ]
        })
    }

    fn head_faces() -> Value {
        // 实机标定：HEAD_EHA_DN2400_Body_5（切线 x=4000，直边 40，总深 640）。
        json!({
            "faces": [
                { "surface_type": "spline", "plane_normal": null, "centroid": [4383.7, 0.0, 0.0] },
                { "surface_type": "cylinder",
                  "cylinder": { "axis": [1.0, 0.0, 0.0], "origin": [4000.0, 0.0, 0.0], "radius": 1214.0 },
                  "plane_normal": null, "centroid": [4020.0, 0.0, 0.0] },
                { "surface_type": "cylinder",
                  "cylinder": { "axis": [1.0, 0.0, 0.0], "origin": [4000.0, 0.0, 0.0], "radius": 1200.0 },
                  "plane_normal": null, "centroid": [4020.0, 0.0, 0.0] },
                { "surface_type": "plane", "plane_normal": [-1.0, 0.0, 0.0], "centroid": [4000.0, 0.0, 0.0] },
                { "surface_type": "spline", "plane_normal": null, "centroid": [4376.5, 0.0, 0.0] }
            ]
        })
    }

    fn nozzle_faces() -> Value {
        // 实机标定：NOZZLE_N1_DN100（接管外径 114.3、法兰 Ø220、8×Ø18 螺栓孔）。
        let bolt = |x: f64, z: f64| {
            json!({ "surface_type": "cylinder",
                    "cylinder": { "axis": [0.0, 1.0, 0.0], "origin": [x, 1384.0, z], "radius": 9.0 },
                    "plane_normal": null, "centroid": [x, 1404.0, z] })
        };
        json!({
            "faces": [
                { "surface_type": "cylinder",
                  "cylinder": { "axis": [0.0, 1.0, 0.0], "origin": [2000.0, 1204.0, 0.0], "radius": 51.15 },
                  "plane_normal": null, "centroid": [2000.0, 1314.75, 0.0] },
                { "surface_type": "cylinder",
                  "cylinder": { "axis": [0.0, 1.0, 0.0], "origin": [2000.0, 1214.0, 0.0], "radius": 57.15 },
                  "plane_normal": null, "centroid": [2000.0, 1293.0, 0.0] },
                { "surface_type": "cylinder",
                  "cylinder": { "axis": [0.0, 1.0, 0.0], "origin": [2000.0, 1372.0, 0.0], "radius": 66.08 },
                  "plane_normal": null, "centroid": [2000.0, 1383.0, 0.0] },
                { "surface_type": "cylinder",
                  "cylinder": { "axis": [0.0, 1.0, 0.0], "origin": [2000.0, 1413.5, 0.0], "radius": 77.0 },
                  "plane_normal": null, "centroid": [2000.0, 1414.75, 0.0] },
                { "surface_type": "cylinder",
                  "cylinder": { "axis": [0.0, 1.0, 0.0], "origin": [2000.0, 1394.0, 0.0], "radius": 110.0 },
                  "plane_normal": null, "centroid": [2000.0, 1404.0, 0.0] },
                bolt(2063.6, -63.6), bolt(2090.0, 0.0), bolt(2063.6, 63.6), bolt(2000.0, 90.0),
                bolt(1936.4, 63.6), bolt(1910.0, 0.0), bolt(1936.4, -63.6), bolt(2000.0, -90.0),
                { "surface_type": "plane", "plane_normal": [0.0, -1.0, 0.0], "centroid": [2000.0, 1394.0, 0.0] },
                { "surface_type": "plane", "plane_normal": [0.0, 1.0, 0.0], "centroid": [2000.0, 1414.0, 0.0] },
                { "surface_type": "plane", "plane_normal": [0.0, 1.0, 0.0], "centroid": [2000.0, 1214.0, 0.0] },
                { "surface_type": "plane", "plane_normal": [0.0, -1.0, 0.0], "centroid": [2000.0, 1372.0, 0.0] },
                { "surface_type": "plane", "plane_normal": [0.0, 1.0, 0.0], "centroid": [2000.0, 1415.5, 0.0] }
            ]
        })
    }

    fn box_faces() -> Value {
        json!({
            "faces": [
                { "surface_type": "plane", "plane_normal": [1.0, 0.0, 0.0], "centroid": [100.0, 0.0, 0.0] },
                { "surface_type": "plane", "plane_normal": [-1.0, 0.0, 0.0], "centroid": [0.0, 0.0, 0.0] },
                { "surface_type": "plane", "plane_normal": [0.0, 1.0, 0.0], "centroid": [50.0, 80.0, 0.0] },
                { "surface_type": "plane", "plane_normal": [0.0, -1.0, 0.0], "centroid": [50.0, -80.0, 0.0] },
                { "surface_type": "plane", "plane_normal": [0.0, 0.0, 1.0], "centroid": [50.0, 0.0, 60.0] },
                { "surface_type": "plane", "plane_normal": [0.0, 0.0, -1.0], "centroid": [50.0, 0.0, -60.0] }
            ]
        })
    }

    #[test]
    fn hollow_cylinder_pair_is_shell() {
        let g = classify(&shell_faces(), None, "筒体-1").expect("应识别为筒节");
        assert_eq!(g.kind, "shell");
        assert_eq!(
            g.params.get("diameter_mm").and_then(|v| v.as_f64()),
            Some(2400.0)
        );
        assert_eq!(
            g.params
                .get("nominal_thickness_mm")
                .and_then(|v| v.as_f64()),
            Some(14.0)
        );
        assert_eq!(
            g.params.get("length_mm").and_then(|v| v.as_f64()),
            Some(4000.0)
        );
        assert!(g.confidence >= 0.8);
    }

    #[test]
    fn dn_in_name_boosts_confidence() {
        let plain = classify(&shell_faces(), None, "part_a").expect("壳体");
        let named = classify(&shell_faces(), None, "壳体-DN2400").expect("壳体");
        assert!(named.confidence > plain.confidence);
    }

    #[test]
    fn revolved_faces_with_short_flange_is_eha_head() {
        let g = classify(&head_faces(), None, "head_a").expect("应识别为封头");
        assert_eq!(g.kind, "elliptical_head");
        assert_eq!(
            g.params.get("diameter_mm").and_then(|v| v.as_f64()),
            Some(2400.0)
        );
        assert_eq!(
            g.params
                .get("nominal_thickness_mm")
                .and_then(|v| v.as_f64()),
            Some(14.0)
        );
    }

    #[test]
    fn small_cylinder_family_with_bolts_is_nozzle() {
        let g = classify(&nozzle_faces(), None, "N1").expect("应识别为管口");
        assert_eq!(g.kind, "nozzle");
        assert_eq!(g.params.get("dn").and_then(|v| v.as_f64()), Some(100.0));
        assert_eq!(
            g.params.get("pipe_series").and_then(|v| v.as_str()),
            Some("A")
        );
        assert!(g.confidence >= 0.8);
    }

    #[test]
    fn plain_box_is_unmanaged() {
        assert!(classify(&box_faces(), None, "铭牌底板").is_none());
    }

    #[test]
    fn dn_reverse_lookup_matches_forward_table() {
        assert_eq!(catalog::dn_from_pipe_od(114.3), Some((100.0, "A")));
        assert_eq!(catalog::dn_from_pipe_od(108.0), Some((100.0, "B")));
        assert_eq!(catalog::dn_from_pipe_od(115.0), Some((100.0, "A")));
        assert_eq!(catalog::dn_from_pipe_od(200.0), None);
    }

    #[test]
    fn tag_extraction_from_manual_names() {
        assert_eq!(tag_from_name("N3"), Some("N3".into()));
        assert_eq!(tag_from_name("m2"), None, "小写不收，避免歧义");
        assert_eq!(tag_from_name("管口-7"), None);
    }

    #[test]
    fn nearest_angle_hits_cardinal_directions() {
        assert_eq!(nearest_angle(&[0.0, 1.0, 0.0]), 0.0);
        assert_eq!(nearest_angle(&[0.0, -1.0, 0.0]), 180.0);
        // 约定：沿 +X 看，0°=+Y，顺时针 → 90° = −Z，270° = +Z。
        assert_eq!(nearest_angle(&[0.0, 0.0, -1.0]), 90.0);
        assert_eq!(nearest_angle(&[0.0, 0.0, 1.0]), 270.0);
    }

    #[test]
    fn colinear_and_parallel_math() {
        let c1 = Cyl {
            axis: [1.0, 0.0, 0.0],
            origin: [0.0, 0.0, 0.0],
            radius: 10.0,
        };
        let c2 = Cyl {
            axis: [1.0, 0.0, 0.0],
            origin: [50.0, 0.0, 0.0],
            radius: 8.0,
        };
        let c3 = Cyl {
            axis: [1.0, 0.0, 0.0],
            origin: [50.0, 5.0, 0.0],
            radius: 8.0,
        };
        assert!(colinear(&c1, &c2));
        assert!(!colinear(&c1, &c3));
    }

    #[test]
    fn scan_truncates_gracefully_before_host_call_limit() {
        let comps: Vec<Value> = (1..=140)
            .map(|i| json!({ "name": format!("PART_{i}"), "parent": 0, "bodies": [format!("B_{i}")] }))
            .collect();
        let res = store::with_test_commands(
            move |command, _| match command {
                "storage.get" => Ok(json!({ "document": Value::Null, "format": 2 })),
                "component.list" => Ok(json!({ "components": comps })),
                "model.faces" => Ok(json!({ "faces": [] })),
                "inspect.measure" => Ok(json!({ "bodies": [] })),
                _ => panic!("未预期命令 {command}"),
            },
            scan,
        );
        let val = res.expect("达到截断边界应正常返回而非超限报错");
        assert_eq!(val["ok"], json!(true));
        assert_eq!(val["truncated"], json!(true));
        assert!(val["scanned"].as_u64().unwrap() <= 96);
    }

    #[test]
    fn dn200_flanged_nozzle_not_misclassified_as_shell_and_left_head_has_direction() {
        // DN200 A 系列 (OD=219.1, r=109.55, ID=203.1, r=101.55) + 法兰外圆 (OD=340, r=170)
        let dn200_noz = json!({
            "faces": [
                { "surface_type": "cylinder", "cylinder": { "axis": [0, 1, 0], "origin": [500, 1000, 0], "radius": 170.0 } },
                { "surface_type": "cylinder", "cylinder": { "axis": [0, 1, 0], "origin": [500, 950, 0], "radius": 109.55 } },
                { "surface_type": "cylinder", "cylinder": { "axis": [0, 1, 0], "origin": [500, 950, 0], "radius": 101.55 } },
                { "surface_type": "plane", "plane_normal": [0, 1, 0], "centroid": [500, 1012, 0] },
                { "surface_type": "plane", "plane_normal": [0, -1, 0], "centroid": [500, 988, 0] }
            ]
        });
        let g = classify(&dn200_noz, None, "N2").expect("应识别为管口而非筒节");
        assert_eq!(g.kind, "nozzle");
        assert_eq!(g.params.get("dn").and_then(|v| v.as_f64()), Some(200.0));

        // 样条面质心在直边切线 -X 侧 → 应推导出 direction = "-X"
        let left_head = json!({
            "faces": [
                { "surface_type": "cylinder", "cylinder": { "axis": [1, 0, 0], "origin": [0, 0, 0], "radius": 1214.0 } },
                { "surface_type": "cylinder", "cylinder": { "axis": [1, 0, 0], "origin": [0, 0, 0], "radius": 1200.0 } },
                { "surface_type": "bspline", "centroid": [-350, 0, 0] }
            ]
        });
        let gh = classify(&left_head, None, "左封头").expect("应识别为椭圆封头");
        assert_eq!(gh.kind, "elliptical_head");
        assert_eq!(gh.params.get("direction").and_then(|v| v.as_str()), Some("-X"));
    }
}
