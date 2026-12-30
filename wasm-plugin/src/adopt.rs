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

/// 单次扫描最多分析的实体数（每件约 2 次宿主调用，host_calls 上限 256）。
const SCAN_BODY_CAP: usize = 96;
/// `pv-adopt` 循环前预留宿主调用余量，避免大型装配扫描撞顶 256。
const ADOPT_HOST_RESERVE: u32 = 16;
/// 冲突扫描最多检查的未纳管实体数。
const CONFLICT_SCAN_CAP: usize = 30;

// ---------- 宿主面数据 ----------

#[derive(Debug, Clone)]
struct Cyl {
    axis: [f64; 3],
    origin: [f64; 3],
    radius: f64,
}

#[derive(Debug, Clone)]
struct Face {
    surface: String,
    cyl: Option<Cyl>,
    /// 球面半径（surface_type == sphere 时宿主会带 sphere 记录）。
    sphere_radius: Option<f64>,
    normal: Option<[f64; 3]>,
    centroid: [f64; 3],
}

fn vec3(v: Option<&Value>) -> Option<[f64; 3]> {
    let arr = v?.as_array()?;
    if arr.len() < 3 {
        return None;
    }
    Some([arr[0].as_f64()?, arr[1].as_f64()?, arr[2].as_f64()?])
}

const EMPTY_FACES: &[Value] = &[];

fn parse_faces(reply: &Value) -> Vec<Face> {
    let mut out = Vec::new();
    let empty: &[Value] = EMPTY_FACES;
    for f in reply
        .get("faces")
        .and_then(|v| v.as_array())
        .map(|a| a.as_slice())
        .unwrap_or(empty)
    {
        let cyl = f.get("cylinder").map(|c| Cyl {
            axis: vec3(c.get("axis")).unwrap_or([1.0, 0.0, 0.0]),
            origin: vec3(c.get("origin")).unwrap_or([0.0, 0.0, 0.0]),
            radius: c.get("radius").and_then(|v| v.as_f64()).unwrap_or(0.0),
        });
        let sphere_radius = f
            .get("sphere")
            .and_then(|s| s.get("radius"))
            .and_then(|v| v.as_f64());
        out.push(Face {
            surface: f
                .get("surface_type")
                .and_then(|v| v.as_str())
                .unwrap_or("other")
                .to_string(),
            cyl,
            sphere_radius,
            normal: vec3(f.get("plane_normal")),
            centroid: vec3(f.get("centroid")).unwrap_or([0.0, 0.0, 0.0]),
        });
    }
    out
}

// ---------- 向量工具 ----------

fn dot(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: &[f64; 3], b: &[f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn len3(a: &[f64; 3]) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

fn unit(a: &[f64; 3]) -> Option<[f64; 3]> {
    let l = len3(a);
    if l < 1e-9 {
        return None;
    }
    Some([a[0] / l, a[1] / l, a[2] / l])
}

/// 轴向平行（忽略正反）。
fn axes_parallel(a: &[f64; 3], b: &[f64; 3]) -> bool {
    unit(a)
        .zip(unit(b))
        .map(|(x, y)| dot(&x, &y).abs() > 0.999)
        .unwrap_or(false)
}

/// 两圆柱同轴线：轴平行且 origin 连线垂直于轴。
fn colinear(c1: &Cyl, c2: &Cyl) -> bool {
    if !axes_parallel(&c1.axis, &c2.axis) {
        return false;
    }
    let axis = unit(&c1.axis).unwrap_or([1.0, 0.0, 0.0]);
    let v = sub(&c2.origin, &c1.origin);
    let along = dot(&v, &axis);
    let radial = [
        v[0] - along * axis[0],
        v[1] - along * axis[1],
        v[2] - along * axis[2],
    ];
    len3(&radial) < 1e-3
}

/// 同轴圆柱分组：轴平行同线归并（忽略正反）。返回 (代表轴正向, 组内圆柱)。
fn group_coaxial(faces: &[Face]) -> Vec<([f64; 3], Vec<&Cyl>)> {
    let mut groups: Vec<([f64; 3], Vec<&Cyl>)> = Vec::new();
    for face in faces {
        let Some(cyl) = &face.cyl else { continue };
        let Some(axis) = unit(&cyl.axis) else {
            continue;
        };
        let found = groups.iter_mut().find(|(ga, members)| {
            axes_parallel(ga, &cyl.axis) && members.iter().all(|m| colinear(m, cyl))
        });
        match found {
            Some((ga, members)) => {
                // 代表轴取正向（x 分量为正），方便端盖跨度计算。
                if ga[0] < 0.0 {
                    *ga = [-ga[0], -ga[1], -ga[2]];
                }
                members.push(cyl);
            }
            None => groups.push((axis, vec![cyl])),
        }
    }
    groups
}

/// 与轴垂直的平面端盖（|n·axis| ≈ 1），返回质心在轴上的投影。
fn end_caps<'a>(faces: &'a [Face], axis: &[f64; 3], cyls: &[&Cyl]) -> Vec<(f64, &'a Face)> {
    let origin_ref = cyls.first().map(|c| c.origin).unwrap_or([0.0; 3]);
    let mut caps = Vec::new();
    for face in faces {
        if face.surface != "plane" {
            continue;
        }
        let Some(n) = &face.normal else { continue };
        if dot(n, axis).abs() < 0.999 {
            continue;
        }
        let along = dot(&sub(&face.centroid, &origin_ref), axis);
        caps.push((along, face));
    }
    caps.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    caps
}

// ---------- 分类 ----------

#[derive(Debug, Clone)]
pub struct Guess {
    /// shell / elliptical_head / nozzle / flat_head / spherical_head
    pub kind: &'static str,
    /// 0.0 ~ 1.0；<1 时确认表单要求人工核对关键参数。
    pub confidence: f64,
    pub params: Map<String, Value>,
    /// 分类器无法从几何得到的必填参数（确认时须人工补）。
    pub missing: Vec<&'static str>,
    /// 识别依据（人读）。
    pub signals: Vec<String>,
    /// 包络中心（世界 mm），确认阶段用于归属父件与轴向定位。
    pub center: [f64; 3],
}

fn map2(values: &[(&str, Value)]) -> Map<String, Value> {
    values
        .iter()
        .map(|(k, v)| (k.to_string(), v.clone()))
        .collect()
}

fn r2(v: f64) -> Value {
    json!((v * 100.0).round() / 100.0)
}

/// 命名启发式：只作置信度加成，绝不作判据。
fn name_bonus(name: &str, kind: &str, di: f64) -> f64 {
    let lower = name.to_lowercase();
    let keyword = match kind {
        "shell" => lower.contains("shell") || lower.contains("筒"),
        "elliptical_head" => lower.contains("head") || lower.contains("封") || lower.contains("椭"),
        "nozzle" => {
            lower.contains('n') && lower.chars().any(|c| c.is_ascii_digit())
                || lower.contains("nozzle")
                || lower.contains("管")
        }
        "flat_head" => lower.contains("平盖") || lower.contains("flat") || lower.contains("盲"),
        "spherical_head" => lower.contains("球") || lower.contains("sphere"),
        _ => false,
    };
    // 名字里带 DN 数值且与几何吻合 → 强佐证。
    let dn_match = extract_dn(&lower)
        .map(|d| (d - di).abs() < 5.0)
        .unwrap_or(false);
    let mut bonus = 0.0;
    if keyword {
        bonus += 0.05;
    }
    if dn_match {
        bonus += 0.1;
    }
    bonus
}

/// 提取名字里的 DN 数值（如 "筒体-DN2400" → 2400.0）。
fn extract_dn(lower: &str) -> Option<f64> {
    let bytes = lower.as_bytes();
    let mut i = 0;
    while i + 2 < bytes.len() {
        if bytes[i] == b'd' && bytes[i + 1] == b'n' {
            let start = i + 2;
            let mut end = start;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            if end > start {
                return lower[start..end].parse::<f64>().ok();
            }
        }
        i += 1;
    }
    None
}

/// 筒节判定：同轴圆柱组 + 两端垂直端盖。
/// 空心（圆柱对）→ 完整参数；实心（单圆柱）→ 缺壁厚待人工补。
fn guess_shell_or_flat(
    axis: &[f64; 3],
    cyls: &[&Cyl],
    faces: &[Face],
    name: &str,
) -> Option<Guess> {
    let mut radii: Vec<f64> = Vec::new();
    for c in cyls {
        if !radii.iter().any(|r| (*r - c.radius).abs() < 0.5) {
            radii.push(c.radius);
        }
    }
    radii.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
    let r_out = *radii.first()?;
    let dia = 2.0 * r_out;
    if !(300.0..=10000.0).contains(&dia) {
        return None;
    }
    let caps = end_caps(faces, axis, cyls);
    if caps.len() < 2 {
        return None;
    }
    let length = caps[caps.len() - 1].0 - caps[0].0;
    if !(10.0..=50000.0).contains(&length) {
        return None;
    }

    if radii.len() >= 2 {
        let r_in = radii[1];
        let thickness = r_out - r_in;
        if !(2.0..=200.0).contains(&thickness) {
            return None;
        }
        let di = 2.0 * r_in;
        let base = 0.85 + name_bonus(name, "shell", di);
        let mut params = map2(&[
            ("diameter_basis", json!("ID")),
            ("diameter_mm", r2(di)),
            ("nominal_thickness_mm", r2(thickness)),
            ("length_mm", json!((length * 10.0).round() / 10.0)),
        ]);
        params.insert("diameter_basis".into(), json!("ID"));
        return Some(Guess {
            kind: "shell",
            confidence: base.min(0.95),
            params,
            missing: vec!["material"],
            signals: vec![
                format!(
                    "同轴圆柱对 Ø{:.1}/Ø{:.1}，壁厚 {:.2}",
                    2.0 * r_out,
                    di,
                    thickness
                ),
                format!("端盖间距 {:.1}", length),
            ],
            center: centroid_of(caps[0].1.centroid, caps[caps.len() - 1].1.centroid),
        });
    }

    // 实心单圆柱：薄而粗 → 平盖候选；否则实心筒节坯（缺壁厚）。
    let flat_like = thickness_flat_like(&length, dia, name);
    let center = centroid_of(caps[0].1.centroid, caps[caps.len() - 1].1.centroid);
    if flat_like.0 {
        return Some(Guess {
            kind: "flat_head",
            confidence: (0.55 + name_bonus(name, "flat_head", dia)).min(0.8),
            params: map2(&[
                ("diameter_basis", json!("ID")),
                ("diameter_mm", r2(dia)),
                ("thickness_mm", r2(length)),
            ]),
            missing: vec!["material"],
            signals: vec![format!(
                "实心圆盘 Ø{:.1} × {:.1}（{}）",
                dia, length, flat_like.1
            )],
            center,
        });
    }
    Some(Guess {
        kind: "shell",
        confidence: 0.6,
        params: map2(&[
            ("diameter_basis", json!("ID")),
            ("diameter_mm", r2(dia)),
            ("length_mm", json!((length * 10.0).round() / 10.0)),
        ]),
        missing: vec!["nominal_thickness_mm", "material"],
        signals: vec![format!(
            "实心圆柱 Ø{:.1} × {:.1}，无内腔（壁厚需人工补）",
            dia, length
        )],
        center,
    })
}

/// 平盖形状直觉：厚度 ≤ 0.3×直径 且 ≤ 300 mm。
fn thickness_flat_like(length: &f64, dia: f64, name: &str) -> (bool, String) {
    let lower = name.to_lowercase();
    if lower.contains("平盖") || lower.contains("flat") || lower.contains("盲板") {
        return (true, "命名含平盖/盲板".into());
    }
    if *length <= 0.3 * dia && *length <= 300.0 {
        return (true, "厚径比符合圆板".into());
    }
    (false, "厚径比更像筒节坯".into())
}

fn centroid_of(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        (a[0] + b[0]) / 2.0,
        (a[1] + b[1]) / 2.0,
        (a[2] + b[2]) / 2.0,
    ]
}

/// EHA 封头判定：非柱非面的回转面（样条）+ 短直边同轴圆柱对。
fn guess_elliptical_head(
    axis: &[f64; 3],
    cyls: &[&Cyl],
    faces: &[Face],
    name: &str,
) -> Option<Guess> {
    let spline_count = faces
        .iter()
        .filter(|f| f.surface != "cylinder" && f.surface != "plane" && f.surface != "sphere")
        .count();
    if spline_count < 1 {
        return None;
    }
    let mut radii: Vec<f64> = Vec::new();
    for c in cyls {
        if !radii.iter().any(|r| (*r - c.radius).abs() < 0.5) {
            radii.push(c.radius);
        }
    }
    radii.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
    if radii.len() < 2 {
        return None;
    }
    let thickness = radii[0] - radii[1];
    if !(2.0..=200.0).contains(&thickness) {
        return None;
    }
    let dia = 2.0 * radii[1];
    if !(300.0..=5000.0).contains(&dia) {
        return None;
    }
    // 直边段短：同组圆柱质心跨度 ≤ 200。
    let axis_span = cyls
        .iter()
        .map(|c| dot(&sub(&c.origin, &cyls[0].origin), axis).abs())
        .fold(0.0_f64, |m, v| m.max(v));
    if axis_span > 200.0 {
        return None;
    }
    let di = dia;
    let dir = infer_head_direction(axis, &cyls[0].origin, faces, |f| {
        f.surface != "cylinder" && f.surface != "plane" && f.surface != "sphere"
    });
    Some(Guess {
        kind: "elliptical_head",
        confidence: (0.8 + name_bonus(name, "elliptical_head", di)).min(0.95),
        params: map2(&[
            ("diameter_basis", json!("ID")),
            ("diameter_mm", r2(di)),
            ("nominal_thickness_mm", r2(thickness)),
            ("straight_flange_mm", json!(40.0)),
            ("direction", json!(dir)),
        ]),
        missing: vec!["material"],
        signals: vec![
            format!("回转样条面 ×{spline_count} + 直边圆柱对 Ø{dia:.1}"),
            format!("壁厚 {:.2}", thickness),
        ],
        // 直边圆柱 origin 即切线中心。
        center: cyls[0].origin,
    })
}

/// 球形封头判定：球面特征（带半径）+ 同轴圆柱对接颈。
/// 球半径取自宿主 sphere 记录；没有记录时几何反推不出来，返回 None 交人工判定。
fn guess_spherical_head(faces: &[Face], cyls_main: &[&Cyl], name: &str) -> Option<Guess> {
    let sphere_r = faces
        .iter()
        .filter(|f| f.surface == "sphere")
        .find_map(|f| f.sphere_radius)?;
    let di = 2.0 * sphere_r;
    if !(300.0..=5000.0).contains(&di) {
        return None;
    }
    let center = cyls_main.first().map(|c| c.origin).unwrap_or([0.0; 3]);
    let dir = infer_head_direction(&[1.0, 0.0, 0.0], &center, faces, |f| f.surface == "sphere");
    Some(Guess {
        kind: "spherical_head",
        confidence: (0.7 + name_bonus(name, "spherical_head", di)).min(0.9),
        params: map2(&[
            ("diameter_basis", json!("ID")),
            ("diameter_mm", r2(di)),
            ("direction", json!(dir)),
        ]),
        missing: vec!["nominal_thickness_mm", "material"],
        signals: vec![format!("球面特征 Ø{di:.1} + 圆柱对接颈")],
        center,
    })
}

/// 按曲面质心相对直边切线 `origin` 沿主轴的投影方向推导封头朝向（`+X` 或 `-X`）。
fn infer_head_direction(
    axis: &[f64; 3],
    origin: &[f64; 3],
    faces: &[Face],
    pred: impl Fn(&Face) -> bool,
) -> &'static str {
    let sign = if axis[0] < -0.5 { -1.0 } else { 1.0 };
    let mut sum_proj = 0.0_f64;
    let mut count = 0_usize;
    for f in faces {
        if pred(f) {
            let proj = dot(&sub(&f.centroid, origin), axis) * sign;
            if proj.abs() > 1e-3 {
                sum_proj += proj;
                count += 1;
            }
        }
    }
    if count > 0 && sum_proj < 0.0 {
        "-X"
    } else {
        "+X"
    }
}

/// 管口判定：小半径同轴圆柱族；法兰盘与螺栓孔是强信号。
fn guess_nozzle(axis: &[f64; 3], cyls: &[&Cyl], faces: &[Face], name: &str) -> Option<Guess> {
    let mut radii: Vec<f64> = Vec::new();
    for c in cyls {
        if !radii.iter().any(|r| (*r - c.radius).abs() < 0.5) {
            radii.push(c.radius);
        }
    }
    radii.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
    let r_max = *radii.first()?;
    if r_max >= 450.0 {
        return None;
    }
    // 接管外径：升序找相邻圆柱半径差在壁厚区间 [1.5, 20] 的配对，取外径；
    // 无配对（实心管坯）时最小半径即外径。同一对配对即内外腔，壁厚随之得出。
    let mut radii_asc: Vec<f64> = radii.clone();
    radii_asc.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let wall_pair = radii_asc
        .windows(2)
        .find(|w| w[1] - w[0] >= 1.5 && w[1] - w[0] <= 20.0);
    let pipe_r = wall_pair
        .map(|w| w[1])
        .unwrap_or_else(|| *radii_asc.first().unwrap_or(&r_max));
    let pipe_od = 2.0 * pipe_r;
    if !(10.0..=900.0).contains(&pipe_od) {
        return None;
    }

    // 螺栓孔信号：细圆柱轴平行于主轴，数量 ≥ 4。
    let bolt_count = faces
        .iter()
        .filter(|f| {
            if let Some(c) = &f.cyl {
                c.radius >= 3.0 && c.radius <= 25.0 && axes_parallel(&c.axis, axis)
            } else {
                false
            }
        })
        .count();

    let (dn, series) = catalog::dn_from_pipe_od(pipe_od)
        .map(|(d, s)| (Some(d), Some(s)))
        .unwrap_or((None, None));
    let mut signals = vec![format!("接管外径 Ø{:.1}", pipe_od)];
    let mut confidence = 0.6;
    if bolt_count >= 4 {
        signals.push(format!("螺栓孔 ×{bolt_count}（法兰特征）"));
        confidence += 0.15;
    }
    if r_max > pipe_r + 6.0 {
        signals.push(format!("法兰盘 Ø{:.1}", 2.0 * r_max));
        confidence += 0.1;
    }
    let has_bore = wall_pair.is_some();
    if has_bore {
        signals.push("带内腔（接管壁厚可推）".into());
        confidence += 0.05;
    }

    let mut params = Map::new();
    let mut missing: Vec<&str> = Vec::new();
    match (dn, series) {
        (Some(d), Some(s)) => {
            params.insert("dn".into(), json!(d));
            params.insert("pipe_series".into(), json!(s));
            if s == "B" {
                params.insert("pipe_od_mm".into(), r2(pipe_od));
            }
        }
        _ => {
            missing.push("dn");
            params.insert("pipe_od_mm".into(), r2(pipe_od));
        }
    }
    if let Some(w) = wall_pair {
        params.insert("pipe_thickness_mm".into(), r2(w[1] - w[0]));
    } else {
        missing.push("pipe_thickness_mm");
    }

    // 管口中心：同轴圆柱 origin 均值（都在同一根轴线上）。
    let n = cyls.len().max(1) as f64;
    let mut center = [0.0_f64; 3];
    for c in cyls {
        center[0] += c.origin[0];
        center[1] += c.origin[1];
        center[2] += c.origin[2];
    }
    center = [center[0] / n, center[1] / n, center[2] / n];
    Some(Guess {
        kind: "nozzle",
        confidence: (confidence + name_bonus(name, "nozzle", dn.unwrap_or(0.0) * 2.0)).min(0.95),
        params,
        missing,
        signals,
        center,
    })
}

/// 主体分类：优先强信号（空心柱对 / 回转面 / 球面），再按尺寸走管口或实心件。
pub fn classify(faces_json: &Value, bbox: Option<[f64; 6]>, name: &str) -> Option<Guess> {
    let faces = parse_faces(faces_json);
    if faces.is_empty() {
        return None;
    }
    let mut groups = group_coaxial(&faces);
    groups.sort_by_key(|a| std::cmp::Reverse(a.1.len()));
    let (axis, cyls) = groups.first()?.clone();
    let unit_axis = unit(&axis)?;

    if cyls.len() >= 2 {
        if let Some(g) = guess_elliptical_head(&unit_axis, &cyls, &faces, name) {
            return Some(g);
        }
        if let Some(g) = guess_spherical_head(&faces, &cyls, name) {
            return Some(g);
        }
        // DN150+ 带法兰管口/人孔具有同轴多阶梯圆柱或螺栓孔阵列，必须在 guess_shell_or_flat 之前优先识别。
        let mut uniq_r: Vec<f64> = Vec::new();
        for c in &cyls {
            if !uniq_r.iter().any(|r| (*r - c.radius).abs() < 0.5) {
                uniq_r.push(c.radius);
            }
        }
        let max_r = uniq_r.iter().copied().fold(0.0_f64, f64::max);
        let bolt_holes = faces
            .iter()
            .filter_map(|f| f.cyl.as_ref())
            .filter(|c| (4.0..=30.0).contains(&c.radius) && dot(&c.axis, &unit_axis).abs() > 0.98)
            .filter(|c| {
                let v = sub(&c.origin, &cyls[0].origin);
                let along = dot(&v, &unit_axis);
                let d_perp = len3(&[
                    v[0] - along * unit_axis[0],
                    v[1] - along * unit_axis[1],
                    v[2] - along * unit_axis[2],
                ]);
                d_perp > 20.0
            })
            .count();
        if max_r < 450.0 && (bolt_holes >= 4 || uniq_r.len() >= 3) {
            if let Some(g) = guess_nozzle(&unit_axis, &cyls, &faces, name) {
                return Some(g);
            }
        }
        if let Some(g) = guess_shell_or_flat(&unit_axis, &cyls, &faces, name) {
            return Some(g);
        }
    }

    // 单圆柱：先看是不是接管短节，再走筒节/平盖。
    if !cyls.is_empty() {
        let max_r = cyls.iter().map(|c| c.radius).fold(0.0_f64, f64::max);
        if max_r < 450.0 {
            if let Some(g) = guess_nozzle(&unit_axis, &cyls, &faces, name) {
                return Some(g);
            }
        }
        if let Some(g) = guess_shell_or_flat(&unit_axis, &cyls, &faces, name) {
            return Some(g);
        }
    }

    let _ = bbox;
    None
}

// ---------- 识别入口（pv-adopt，只读） ----------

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

#[derive(Debug, serde::Deserialize)]
struct ConfirmItem {
    component: String,
    kind: String,
    #[serde(default)]
    params: Option<Map<String, Value>>,
}

#[derive(Debug, serde::Deserialize)]
struct ConfirmInput {
    #[serde(default)]
    if_revision: Option<u64>,
    #[serde(default)]
    orientation: Option<String>,
    #[serde(default)]
    items: Option<Vec<ConfirmItem>>,
    /// 桌面端标量确认模式：`"all"`（一键收编全部候选）或 `"by_names_csv"`（按逗号分隔组件名收编）。
    #[serde(default)]
    confirm_mode: Option<String>,
    #[serde(default)]
    selected_components: Option<String>,
    #[serde(default)]
    default_material: Option<String>,
}

const SUPPORTED_KINDS: &[&str] = &[
    "shell",
    "elliptical_head",
    "nozzle",
    "spherical_head",
    "flat_head",
];

pub fn confirm(raw: &Value) -> Result<Value, crate::craft::plugin::types::PluginError> {
    let input: ConfirmInput = serde_json::from_value(raw.clone())
        .map_err(|e| invalid("items", format!("确认清单格式错误：{e}")))?;

    let items: Vec<ConfirmItem> = match input.items {
        Some(list) if !list.is_empty() => list,
        _ => {
            let mode = input
                .confirm_mode
                .as_deref()
                .unwrap_or("all")
                .trim()
                .to_ascii_lowercase();
            let filter_names: HashSet<String> = input
                .selected_components
                .as_deref()
                .unwrap_or("")
                .split([',', '，', ';', '；', '\n'])
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
            if mode == "by_names_csv" && filter_names.is_empty() {
                return Err(invalid(
                    "selected_components",
                    "按组件名收编时请填写逗号分隔的组件名（可先运行「收编扫描」查看候选名）",
                ));
            }
            let scan_reply = scan()?;
            let default_mat = input
                .default_material
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Q345R")
                .to_string();
            let mut auto_items = Vec::new();
            if let Some(cands) = scan_reply.get("candidates").and_then(Value::as_array) {
                for cand in cands {
                    let Some(comp) = cand.get("component").and_then(Value::as_str) else {
                        continue;
                    };
                    let Some(kind) = cand.get("kind").and_then(Value::as_str) else {
                        continue;
                    };
                    if !SUPPORTED_KINDS.contains(&kind) {
                        continue;
                    }
                    if mode == "by_names_csv" && !filter_names.contains(comp) {
                        continue;
                    }
                    let mut overrides = Map::new();
                    overrides.insert("material".into(), json!(default_mat));
                    auto_items.push(ConfirmItem {
                        component: comp.to_string(),
                        kind: kind.to_string(),
                        params: Some(overrides),
                    });
                }
            }
            if auto_items.is_empty() {
                return Err(invalid(
                    "items",
                    "未找到可收编的候选构件；请先在设计中建好实体或核对所选组件名",
                ));
            }
            auto_items
        }
    };

    for item in &items {
        if !SUPPORTED_KINDS.contains(&item.kind.as_str()) {
            return Err(invalid(
                "items.kind",
                format!(
                    "暂不支持收编为 {}；本版本支持 {}",
                    item.kind,
                    SUPPORTED_KINDS.join("/")
                ),
            ));
        }
    }

    let mut doc = store::open(input.if_revision)?;
    if let Some(orientation) = &input.orientation {
        if orientation != "horizontal" && orientation != "vertical" {
            return Err(invalid(
                "orientation",
                "orientation 只能是 horizontal 或 vertical",
            ));
        }
        doc.assembly_mut().orientation = orientation.clone();
    }

    let live_all = live_components()?;
    let live: HashMap<&str, &LiveComp> = live_all.iter().map(|c| (c.name.as_str(), c)).collect();
    let (_, managed_bodies) = managed_ids(&doc);

    // 重新识别（确认阶段拿最新几何），应用人工覆盖。
    struct Resolved {
        comp_name: String,
        body: String,
        kind: String,
        params: Map<String, Value>,
        center: [f64; 3],
    }
    let mut resolved: Vec<Resolved> = Vec::new();
    let mut already: Vec<Value> = Vec::new();
    let mut errors: Vec<Value> = Vec::new();

    let total_items = items.len().max(1) as f32;
    for (idx, item) in items.iter().enumerate() {
        check_cancelled()?;
        control::progress(
            0.5 * (idx as f32) / total_items,
            &format!("收编识别 {}", item.component),
        );
        let Some(comp) = live.get(item.component.as_str()) else {
            errors.push(json!({
                "component": item.component,
                "reason": "组件在当前设计中不存在（已被删除或重命名？）"
            }));
            continue;
        };
        let Some(body) = comp.bodies.first().cloned() else {
            errors.push(json!({ "component": item.component, "reason": "组件没有实体" }));
            continue;
        };
        if managed_bodies.contains(&body) {
            already.push(json!({ "component": item.component, "body": body }));
            continue;
        }
        let faces_reply = store::cmd("model.faces", json!({ "body": body }))?;
        let guess = classify(&faces_reply, None, &comp.name);
        let mut params = guess.as_ref().map(|g| g.params.clone()).unwrap_or_default();
        let center = guess.as_ref().map(|g| g.center).unwrap_or([0.0; 3]);
        if let Some(overrides) = &item.params {
            for (k, v) in overrides {
                params.insert(k.clone(), v.clone());
            }
        }
        // 必填参数把关：分类失败且人工也没给的，明确拒绝而不是猜。
        let required: &[&str] = match item.kind.as_str() {
            "shell" => &["diameter_mm", "nominal_thickness_mm", "length_mm"],
            "elliptical_head" => &["diameter_mm", "nominal_thickness_mm"],
            "spherical_head" => &["diameter_mm", "nominal_thickness_mm"],
            "flat_head" => &["diameter_mm", "thickness_mm"],
            _ => &[],
        };
        for key in required {
            if !params.contains_key(*key) {
                return Err(invalid(
                    "items.params",
                    format!(
                        "{} 收编为 {} 缺少必填参数 {}（几何识别失败且人工未提供）",
                        item.component, item.kind, key
                    ),
                ));
            }
        }
        params.insert("body".into(), json!(body));
        resolved.push(Resolved {
            comp_name: comp.name.clone(),
            body,
            kind: item.kind.clone(),
            params,
            center,
        });
    }

    // 主构件按串联轴排序（卧式按 X，立式按 Z），先落库，再对「全部受管主构件」
    // 统一算串联槽位（与 sync_layout 同一口径，已收编的旧主构件一并参与定位）。
    let vertical = doc
        .assembly()
        .map(|a| a.orientation.eq_ignore_ascii_case("vertical"))
        .unwrap_or(false);
    let axis_idx = if vertical { 2usize } else { 0usize };
    let mut mains: Vec<&Resolved> = resolved.iter().filter(|r| r.kind != "nozzle").collect();
    mains.sort_by(|a, b| {
        a.center[axis_idx]
            .partial_cmp(&b.center[axis_idx])
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut adopted: Vec<Value> = Vec::new();
    let start_key = if vertical { "start_z_mm" } else { "start_x_mm" };
    for r in &mains {
        let id = doc.next_id(prefix_for(&r.kind));
        let mut main_params = r.params.clone();
        if !main_params.contains_key(start_key) {
            if let Some(len) = topology::axial_length_mm(&r.kind, &main_params) {
                let approx_start = if r.kind == "shell" || r.kind == "flat_head" {
                    r.center[axis_idx] - len * 0.5
                } else {
                    r.center[axis_idx]
                };
                main_params.insert(start_key.into(), json!(approx_start));
            }
        }
        doc.assembly_mut().main_components.push(MainComponent {
            id: id.clone(),
            kind: r.kind.clone(),
            component: r.comp_name.clone(),
            params: main_params,
            extra: Map::new(),
        });
        adopted.push(json!({
            "id": id,
            "kind": r.kind,
            "component": r.comp_name,
        }));
    }

    // 全装配串联槽位（含既有受管件）：id → [start, end]。
    let slot_map: HashMap<String, (f64, f64)> = {
        let assembly = doc.assembly().cloned().unwrap_or_default();
        let slots = topology::layout(&assembly.main_components).map_err(|e| {
            invalid(
                "items",
                format!("收编清单无法与既有受管件串联成连续轴：{e}"),
            )
        })?;
        slots
            .into_iter()
            .map(|s| {
                let end = s.end_mm();
                (s.id, (s.start_mm, end))
            })
            .collect()
    };

    // 管口：按串联轴包含关系归属父件；方位角按朝向用插件自己的径向函数反查。
    // 卧式：axial_ref + axial_pos_mm（自切线）→ abs_x_mm；
    // 立式：elevation_datum(vessel_base) + elevation_mm（自底部基准量到中心线）→ abs_z_mm。
    for r in resolved.iter().filter(|r| r.kind == "nozzle") {
        check_cancelled()?;
        control::progress(0.8, &format!("归属收编管口 {}", r.comp_name));
        let parent = doc
            .assembly()
            .and_then(|a| {
                a.main_components.iter().find(|c| {
                    slot_map
                        .get(&c.id)
                        .map(|(s, e)| {
                            r.center[axis_idx] >= *s - 1.0 && r.center[axis_idx] <= *e + 1.0
                        })
                        .unwrap_or(false)
                })
            })
            .cloned();
        let Some(parent) = parent else {
            errors.push(json!({
                "component": r.comp_name,
                "reason": format!(
                    "管口{}位置 {:.0} 不在任何受管主构件范围内，未收编",
                    if vertical { "标高" } else { "轴向" },
                    r.center[axis_idx]
                )
            }));
            continue;
        };
        let mut axis_guess = nozzle_axis_of(&r.body)?;
        // 使用管口质心相对主轴线的径向矢量校准外指符号，防止反轴建模导致方位角偏差 180°。
        let outward = if vertical {
            [r.center[0], r.center[1], 0.0]
        } else {
            [0.0, r.center[1], r.center[2]]
        };
        if dot(&outward, &outward) > 1.0 && dot(&axis_guess, &outward) < 0.0 {
            axis_guess = [-axis_guess[0], -axis_guess[1], -axis_guess[2]];
        }
        let angle = if vertical {
            nearest_angle_vertical(&axis_guess)
        } else {
            nearest_angle(&axis_guess)
        };
        let tag = tag_from_name(&r.comp_name).unwrap_or_else(|| auto_tag(doc.assembly()));
        let mut params = r.params.clone();
        params.insert("tag".into(), json!(tag));
        params.insert("parent_id".into(), json!(parent.id));
        if vertical {
            let origin_z = doc.assembly().map(|a| a.origin_mm[2]).unwrap_or(0.0);
            params.insert("elevation_datum".into(), json!("vessel_base"));
            params.insert(
                "elevation_mm".into(),
                json!(((r.center[2] - origin_z) * 10.0).round() / 10.0),
            );
            params.insert("abs_z_mm".into(), json!(r.center[2]));
        } else {
            let (start, _end) = slot_map.get(&parent.id).copied().unwrap_or((0.0, 0.0));
            params.insert("axial_ref".into(), json!("left_tl"));
            params.insert(
                "axial_pos_mm".into(),
                json!(((r.center[0] - start) * 10.0).round() / 10.0),
            );
            params.insert("abs_x_mm".into(), json!(r.center[0]));
        }
        params.insert("angle_deg".into(), json!(angle));
        let id = doc.next_id("nozzle");
        doc.assembly_mut().attachments.push(Attachment {
            id: id.clone(),
            kind: "nozzle_manhole".into(),
            parent_id: Some(parent.id.clone()),
            component: Some(r.comp_name.clone()),
            params,
            extra: Map::new(),
        });
        adopted.push(json!({
            "id": id,
            "kind": "nozzle",
            "component": r.comp_name,
            "parent": parent.id,
            "angle_deg": angle,
        }));
    }

    let revision = store::save(&mut doc)?;
    Ok(json!({
        "ok": true,
        "adopted": adopted,
        "already_managed": already,
        "errors": errors,
        "data_revision": revision,
        "note": "未列入清单或收编失败的构件保持未纳管：插件不会移动、修改或删除它们",
    }))
}

fn prefix_for(kind: &str) -> &'static str {
    match kind {
        "shell" => "shell",
        "elliptical_head" | "spherical_head" | "flat_head" => "head",
        _ => "comp",
    }
}

/// 管口主轴（世界系单位向量）：取法兰/接管外径圆柱的轴向。
fn nozzle_axis_of(body: &str) -> Result<[f64; 3], crate::craft::plugin::types::PluginError> {
    let faces_reply = store::cmd("model.faces", json!({ "body": body }))?;
    let faces = parse_faces(&faces_reply);
    let mut groups = group_coaxial(&faces);
    groups.sort_by_key(|a| std::cmp::Reverse(a.1.len()));
    let (axis, _) = groups
        .first()
        .ok_or_else(|| failed("model.faces", format!("实体 {body} 没有可判读的圆柱面")))?;
    unit(axis).ok_or_else(|| failed("model.faces", "轴向向量退化"))
}

/// 方位角反查：与 angle_convention（0°=+Y，顺时针）一致，用插件自己的 radial_dir。
fn nearest_angle(axis: &[f64; 3]) -> f64 {
    nearest_angle_with(axis, crate::core::pipeline::radial_dir)
}

/// 立式方位角反查：沿 -Z 俯视，0°=+Y，顺时针（90°=+X）。
fn nearest_angle_vertical(axis: &[f64; 3]) -> f64 {
    nearest_angle_with(axis, crate::core::pipeline::radial_dir_vertical)
}

fn nearest_angle_with(axis: &[f64; 3], dir_of: fn(f64) -> [f64; 3]) -> f64 {
    let axis = unit(axis).unwrap_or([0.0, 1.0, 0.0]);
    let mut best = 0.0_f64;
    let mut best_dot = -2.0_f64;
    for deg in 0..360u32 {
        let rd = dir_of(deg as f64);
        let d = dot(&rd, &axis);
        if d > best_dot {
            best_dot = d;
            best = deg as f64;
        }
    }
    if best_dot < 0.0 {
        best = (best + 180.0) % 360.0;
    }
    best
}

fn tag_from_name(name: &str) -> Option<String> {
    let trimmed = name.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 2 && (bytes[0] == b'N' || bytes[0] == b'M') {
        let rest = &trimmed[1..];
        if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
            // bytes[0] 是 u8，直接 to_string 会变成 "78"；用切片取字符。
            return Some(trimmed[..1].to_string() + rest);
        }
    }
    None
}

fn auto_tag(assembly: Option<&crate::schema::Assembly>) -> String {
    let mut max = 0u32;
    if let Some(a) = assembly {
        for t in &a.attachments {
            if let Some(tag) = t.params.get("tag").and_then(|v| v.as_str()) {
                if let Some(num) = tag.strip_prefix('N').and_then(|s| s.parse::<u32>().ok()) {
                    max = max.max(num);
                }
            }
        }
    }
    format!("N{}", max + 1)
}

// ---------- 混编冲突扫描（供 pv-sync 调用，只读报告） ----------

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
