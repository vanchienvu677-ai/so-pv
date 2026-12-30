//! 外来三维实体面特征识别（筒节/封头/平盖/管口启发式分类）。

use super::*;

#[derive(Debug, Clone)]
pub(super) struct Cyl {
    pub(super) axis: [f64; 3],
    pub(super) origin: [f64; 3],
    pub(super) radius: f64,
}


#[derive(Debug, Clone)]
pub(super) struct Face {
    pub(super) surface: String,
    cyl: Option<Cyl>,
    /// 球面半径（surface_type == sphere 时宿主会带 sphere 记录）。
    sphere_radius: Option<f64>,
    normal: Option<[f64; 3]>,
    centroid: [f64; 3],
}


pub(super) fn vec3(v: Option<&Value>) -> Option<[f64; 3]> {
    let arr = v?.as_array()?;
    if arr.len() < 3 {
        return None;
    }
    Some([arr[0].as_f64()?, arr[1].as_f64()?, arr[2].as_f64()?])
}


pub(super) const EMPTY_FACES: &[Value] = &[];


pub(super) fn parse_faces(reply: &Value) -> Vec<Face> {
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


pub(super) fn dot(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}


pub(super) fn sub(a: &[f64; 3], b: &[f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}


pub(super) fn len3(a: &[f64; 3]) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}


pub(super) fn unit(a: &[f64; 3]) -> Option<[f64; 3]> {
    let l = len3(a);
    if l < 1e-9 {
        return None;
    }
    Some([a[0] / l, a[1] / l, a[2] / l])
}


/// 轴向平行（忽略正反）。
pub(super) fn axes_parallel(a: &[f64; 3], b: &[f64; 3]) -> bool {
    unit(a)
        .zip(unit(b))
        .map(|(x, y)| dot(&x, &y).abs() > 0.999)
        .unwrap_or(false)
}


/// 两圆柱同轴线：轴平行且 origin 连线垂直于轴。
pub(super) fn colinear(c1: &Cyl, c2: &Cyl) -> bool {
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
pub(super) fn group_coaxial(faces: &[Face]) -> Vec<([f64; 3], Vec<&Cyl>)> {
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
pub(super) fn end_caps<'a>(faces: &'a [Face], axis: &[f64; 3], cyls: &[&Cyl]) -> Vec<(f64, &'a Face)> {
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


pub(super) fn map2(values: &[(&str, Value)]) -> Map<String, Value> {
    values
        .iter()
        .map(|(k, v)| (k.to_string(), v.clone()))
        .collect()
}


pub(super) fn r2(v: f64) -> Value {
    json!((v * 100.0).round() / 100.0)
}


/// 命名启发式：只作置信度加成，绝不作判据。
pub(super) fn name_bonus(name: &str, kind: &str, di: f64) -> f64 {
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
pub(super) fn extract_dn(lower: &str) -> Option<f64> {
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
pub(super) fn guess_shell_or_flat(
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
pub(super) fn thickness_flat_like(length: &f64, dia: f64, name: &str) -> (bool, String) {
    let lower = name.to_lowercase();
    if lower.contains("平盖") || lower.contains("flat") || lower.contains("盲板") {
        return (true, "命名含平盖/盲板".into());
    }
    if *length <= 0.3 * dia && *length <= 300.0 {
        return (true, "厚径比符合圆板".into());
    }
    (false, "厚径比更像筒节坯".into())
}


pub(super) fn centroid_of(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        (a[0] + b[0]) / 2.0,
        (a[1] + b[1]) / 2.0,
        (a[2] + b[2]) / 2.0,
    ]
}


/// EHA 封头判定：非柱非面的回转面（样条）+ 短直边同轴圆柱对。
pub(super) fn guess_elliptical_head(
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
pub(super) fn guess_spherical_head(faces: &[Face], cyls_main: &[&Cyl], name: &str) -> Option<Guess> {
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
pub(super) fn infer_head_direction(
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
pub(super) fn guess_nozzle(axis: &[f64; 3], cyls: &[&Cyl], faces: &[Face], name: &str) -> Option<Guess> {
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

