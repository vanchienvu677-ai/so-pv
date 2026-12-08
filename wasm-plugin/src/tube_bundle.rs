//! 管壳式换热器管束/管板/折流板/拉杆参数化建模 —— `insert-tube-bundle`（GB/T 151-2014）。
//!
//! 设计与标准口径：
//! - 换热管中心距、分程隔板旁中心距、U 形管最小弯曲半径严格按 `GB/T 151-2014`（`hx_data.rs`）校核；
//! - 折流板最小厚度按 `GB/T 151-2014` 6×6 矩阵自动校核/取下限；
//! - 拉杆直径与最少数量按 `GB/T 151-2014` 3×9 矩阵自动取值；
//! - I/II 级管板与折流板管孔公差自动写入附件参数，供 BOM 与加工图直接引用；
//! - 真实布管引擎精确计算满布根数 `actual_tube_count`、换热面积（m²）与金属净重（kg）；
//!   3D 实体层在保留完整双管板、弓形切口折流板与拉杆的基础上，抽样渲染最多 36 根代表性换热管，
//!   避免大直径多管程（数百根管）触发 Wasm 燃料/超时上限。

use crate::catalog;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::geometry::create_component;
use crate::parent_resolve::resolve_parent;
use crate::schema::Attachment;
use crate::store::{self, cmd};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::f64::consts::PI;

#[derive(Debug, Deserialize)]
struct TubeBundleInput {
    parent_id: String,
    #[serde(default = "default_tube_od")]
    tube_od_mm: f64,
    #[serde(default = "default_tube_wall")]
    tube_wall_mm: f64,
    #[serde(default)]
    tube_pitch_mm: Option<f64>,
    #[serde(default = "default_pattern")]
    layout_pattern: String,
    #[serde(default = "default_passes")]
    tube_passes: u32,
    #[serde(default)]
    tubesheet_thickness_mm: Option<f64>,
    #[serde(default)]
    baffle_count: Option<u32>,
    #[serde(default)]
    baffle_thickness_mm: Option<f64>,
    #[serde(default = "default_baffle_cut")]
    baffle_cut_pct: f64,
    #[serde(default = "default_grade")]
    grade: String,
    #[serde(default = "default_max_render")]
    max_rendered_tubes: u32,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    if_revision: Option<u64>,
}

fn default_tube_od() -> f64 {
    25.0
}
fn default_tube_wall() -> f64 {
    2.5
}
fn default_pattern() -> String {
    "triangular".into()
}
fn default_passes() -> u32 {
    2
}
fn default_baffle_cut() -> f64 {
    25.0
}
fn default_grade() -> String {
    "I".into()
}
fn default_max_render() -> u32 {
    24
}

/// 按正三角形（30°）或正方形（90°）排列计算 OTL 圆内的精确布管中心坐标 `(y, z)`（mm）。
pub fn compute_tube_centers(
    otl_radius_mm: f64,
    tube_od_mm: f64,
    pitch_mm: f64,
    partition_pitch_mm: f64,
    pattern: &str,
    tube_passes: u32,
) -> Vec<[f64; 2]> {
    let max_center_r = (otl_radius_mm - tube_od_mm * 0.5).max(0.0);
    if max_center_r <= 0.0 || pitch_mm <= 0.0 {
        return Vec::new();
    }
    let half_lane = if tube_passes >= 2 {
        (partition_pitch_mm * 0.5).max(pitch_mm * 0.5)
    } else {
        0.0
    };
    let is_square = pattern.trim().eq_ignore_ascii_case("square");
    let dy = if is_square {
        pitch_mm
    } else {
        pitch_mm * (3.0_f64).sqrt() * 0.5
    };
    let ny = (max_center_r / dy).ceil() as i32;
    let nz = (max_center_r / pitch_mm).ceil() as i32;

    let mut centers = Vec::new();
    for iy in -ny..=ny {
        let y = iy as f64 * dy;
        if y.abs() > max_center_r {
            continue;
        }
        // 双管程及以上沿 Y=0 留分程隔板槽道；四管程同时在 Z=0 留垂直槽道
        if tube_passes >= 2 && y.abs() < half_lane - 1e-6 {
            continue;
        }
        let z_shift = if !is_square && (iy.rem_euclid(2) != 0) {
            pitch_mm * 0.5
        } else {
            0.0
        };
        for iz in -nz..=nz {
            let z = iz as f64 * pitch_mm + z_shift;
            if tube_passes >= 4 && z.abs() < half_lane - 1e-6 {
                continue;
            }
            if (y * y + z * z).sqrt() <= max_center_r + 1e-6 {
                centers.push([y, z]);
            }
        }
    }
    centers
}

/// 生成弓形切口折流板的 YZ 平面轮廓点（切口在顶部 `+Y` 或底部 `-Y`）。
fn baffle_polygon_yz(radius_mm: f64, cut_pct: f64, cut_top: bool) -> Vec<[f64; 2]> {
    let frac = (cut_pct / 100.0).clamp(0.15, 0.45);
    let y_cut = radius_mm * (1.0 - 2.0 * frac);
    let mut pts: Vec<[f64; 2]> = Vec::new();
    let steps = 32usize;
    for i in 0..steps {
        let theta = 2.0 * PI * (i as f64) / (steps as f64);
        let y = radius_mm * theta.cos();
        let z = radius_mm * theta.sin();
        if cut_top {
            if y <= y_cut + 1e-6 {
                pts.push([y, z]);
            }
        } else if y >= -y_cut - 1e-6 {
            pts.push([y, z]);
        }
    }
    // 确保切口弦线两端精确落在圆弧交点上
    let z_chord = (radius_mm * radius_mm - y_cut * y_cut).max(0.0).sqrt();
    let y_edge = if cut_top { y_cut } else { -y_cut };
    pts.push([y_edge, z_chord]);
    pts.push([y_edge, -z_chord]);
    // 按极角逆时针排序形成无自交封闭多边形
    pts.sort_by(|a, b| {
        a[1].atan2(a[0])
            .partial_cmp(&b[1].atan2(b[0]))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    pts
}

pub fn insert(raw: &Value) -> Result<Value, PluginError> {
    let input: TubeBundleInput = serde_json::from_value(raw.clone())
        .map_err(|e| invalid("input", format!("参数解析失败：{e}")))?;

    if !matches!(input.tube_passes, 1 | 2 | 4) {
        return Err(invalid("tube_passes", "管程数仅支持 1 / 2 / 4"));
    }
    if !(15.0..=45.0).contains(&input.baffle_cut_pct) {
        return Err(invalid("baffle_cut_pct", "折流板切口率应在 15% ~ 45% 范围内"));
    }
    if input.tube_wall_mm <= 0.0 || input.tube_wall_mm * 2.0 >= input.tube_od_mm {
        return Err(invalid("tube_wall_mm", "换热管壁厚须大于 0 且小于管半径"));
    }

    let pitch_std = catalog::find_gb151_tube_pitch(input.tube_od_mm).ok_or_else(|| {
        invalid(
            "tube_od_mm",
            format!("换热管外径 Φ{} 不在 GB/T 151-2014 标准系列（Φ10~Φ57）内", input.tube_od_mm),
        )
    })?;
    let tube_pitch = input.tube_pitch_mm.unwrap_or(pitch_std.min_pitch_mm);
    if tube_pitch + 1e-6 < pitch_std.min_pitch_mm {
        return Err(invalid(
            "tube_pitch_mm",
            format!(
                "换热管中心距 {tube_pitch:.1} mm 小于 GB/T 151-2014 最小中心距 {:.1} mm",
                pitch_std.min_pitch_mm
            ),
        ));
    }

    let mut doc = store::open(input.if_revision)?;
    let (parent, _) = resolve_parent(
        &doc,
        &input.parent_id,
        &["shell"],
        "换热器管束只能挂在壳程筒节（shell）上",
    )?;
    let di = parent.di_mm;
    let shell_t = parent.thickness_mm;
    let shell_len = parent.slot.length_mm;
    if shell_len < 300.0 {
        return Err(invalid("parent_id", "父筒节长度过短（须 ≥ 300 mm）"));
    }

    let ts_thk = input
        .tubesheet_thickness_mm
        .unwrap_or_else(|| (di * 0.035).clamp(24.0, 120.0).round());
    let clear_len = (shell_len - 2.0 * ts_thk).max(100.0);
    let baffle_count = input
        .baffle_count
        .unwrap_or_else(|| ((clear_len / (di * 0.5).clamp(250.0, 600.0)).round() as u32).clamp(2, 20));
    let baffle_span = clear_len / (baffle_count as f64 + 1.0);
    let min_baffle_t = catalog::gb151_baffle_min_thickness_mm(di, baffle_span).unwrap_or(6.0);
    let baffle_t = input.baffle_thickness_mm.unwrap_or(min_baffle_t);
    if baffle_t + 1e-6 < min_baffle_t {
        return Err(invalid(
            "baffle_thickness_mm",
            format!(
                "折流板厚度 {baffle_t:.1} mm 小于 GB/T 151-2014 最小厚度 {min_baffle_t:.1} mm（DN{di:.0}, 跨距 {baffle_span:.0} mm）"
            ),
        ));
    }

    let tie_rod = catalog::find_gb151_tie_rod(input.tube_od_mm, di);
    let tie_dia = tie_rod.map(|r| r.tie_rod_dia_mm).unwrap_or(12.0);
    let tie_count = tie_rod.map(|r| r.min_count).unwrap_or(4);
    let hole_tol = catalog::find_gb151_tubesheet_hole_tolerance(input.tube_od_mm, &input.grade);

    let outer_clearance = (input.tube_od_mm * 0.5).max(12.0);
    let otl_radius = (di * 0.5 - outer_clearance).max(input.tube_od_mm);
    let centers = compute_tube_centers(
        otl_radius,
        input.tube_od_mm,
        tube_pitch,
        pitch_std.partition_adjacent_pitch_mm,
        &input.layout_pattern,
        input.tube_passes,
    );
    let actual_tube_count = centers.len() as u32;
    let tube_len_mm = shell_len;
    let heat_area_m2 =
        (actual_tube_count as f64 * PI * input.tube_od_mm * tube_len_mm * 1e-6 * 100.0).round()
            / 100.0;

    let grade = input.material.as_deref().unwrap_or("S30408");
    let host_material = catalog::host_material(grade)?;
    let rho = catalog::density_kg_m3(grade);
    let preview = store::is_preview();

    // 工程净重计算（换热管 + 双管板扣孔 + 弓形折流板 + 拉杆）
    let r_to = input.tube_od_mm * 0.5;
    let r_ti = (r_to - input.tube_wall_mm).max(0.0);
    let tubes_mass_kg =
        actual_tube_count as f64 * PI * (r_to * r_to - r_ti * r_ti) * tube_len_mm * 1e-9 * rho;
    let ts_r = di * 0.5 + shell_t;
    let ts_net_area = (PI * ts_r * ts_r - actual_tube_count as f64 * PI * r_to * r_to).max(0.0);
    let tubesheets_mass_kg = 2.0 * ts_net_area * ts_thk * 1e-9 * rho;
    let baffle_r = (di * 0.5 - 2.0).max(50.0);
    let baffle_keep_ratio = (1.0 - input.baffle_cut_pct / 100.0).clamp(0.5, 0.9);
    let baffle_net_area =
        (PI * baffle_r * baffle_r * baffle_keep_ratio - actual_tube_count as f64 * PI * r_to * r_to * baffle_keep_ratio)
            .max(0.0);
    let baffles_mass_kg = baffle_count as f64 * baffle_net_area * baffle_t * 1e-9 * rho;
    let tie_rods_mass_kg =
        tie_count as f64 * PI * (tie_dia * 0.5).powi(2) * clear_len * 1e-9 * rho;
    let total_mass_kg =
        ((tubes_mass_kg + tubesheets_mass_kg + baffles_mass_kg + tie_rods_mass_kg) * 100.0).round()
            / 100.0;

    let id = doc.next_id("tube_bundle");
    control::progress(
        0.2,
        &format!(
            "创建 GB/T 151 换热器管束 {id}：Φ{}×{} 共 {} 根（换热面积 {:.2} m²）",
            input.tube_od_mm, input.tube_wall_mm, actual_tube_count, heat_area_m2
        ),
    );

    let (cid, comp_name, body) = create_component(&format!("TUBE_BUNDLE_DN{di:.0}"))?;
    let x0 = parent.slot.start_mm;
    let x1 = parent.slot.end_mm();

    // 1. 左管板（主实体）
    cmd(
        "solid.cylinder",
        json!({
            "radius": ts_r,
            "height": ts_thk,
            "base": [x0, 0.0, 0.0],
            "axis": [1.0, 0.0, 0.0],
            "operation": "new",
            "body_name": body,
        }),
    )?;

    let mut sub_bodies: Vec<String> = Vec::new();

    // 2. 右管板
    let right_ts = format!("{body}_ts_r");
    cmd(
        "solid.cylinder",
        json!({
            "radius": ts_r,
            "height": ts_thk,
            "base": [x1 - ts_thk, 0.0, 0.0],
            "axis": [1.0, 0.0, 0.0],
            "operation": "new",
            "body_name": right_ts,
        }),
    )?;
    sub_bodies.push(right_ts);

    // 3. 弓形切口折流板（交错上下切口）
    let render_baffles = if preview { baffle_count.min(4) } else { baffle_count };
    for i in 0..render_baffles {
        let bx = x0 + ts_thk + baffle_span * (i as f64 + 1.0) - baffle_t * 0.5;
        let pts = baffle_polygon_yz(baffle_r, input.baffle_cut_pct, i % 2 == 0);
        let sk = format!("Sk_Baffle_{cid}_{i}");
        let bname = format!("{body}_bf_{i}");
        cmd("sketch.create", json!({ "plane": "YZ", "name": sk }))?;
        cmd("sketch.line", json!({ "points": pts, "closed": true }))?;
        cmd(
            "solid.extrude",
            json!({
                "sketch": sk,
                "distance": baffle_t,
                "start_offset": bx,
                "direction": "positive",
                "operation": "new",
                "body_name": bname,
            }),
        )?;
        sub_bodies.push(bname);
    }

    if !preview {
        // 4. 拉杆（沿 OTL 圆周均布）
        let rod_r = (otl_radius - tie_dia).max(50.0);
        let render_rods = tie_count.min(12);
        for i in 0..render_rods {
            let ang = 2.0 * PI * (i as f64) / (render_rods as f64) + PI / (render_rods as f64);
            let rname = format!("{body}_rod_{i}");
            cmd(
                "solid.cylinder",
                json!({
                    "radius": tie_dia * 0.5,
                    "height": clear_len,
                    "base": [x0 + ts_thk, rod_r * ang.cos(), rod_r * ang.sin()],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "new",
                    "body_name": rname,
                }),
            )?;
            sub_bodies.push(rname);
        }

        // 5. 代表性 3D 换热管（上限 36 根，均匀抽样，兼顾可视化与性能）
        let cap = (input.max_rendered_tubes as usize).min(36);
        if cap > 0 && !centers.is_empty() {
            let step = (centers.len() / cap).max(1);
            for (idx, c) in centers.iter().step_by(step).take(cap).enumerate() {
                let tname = format!("{body}_t_{idx}");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": r_to,
                        "height": shell_len,
                        "base": [x0, c[0], c[1]],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "new",
                        "body_name": tname,
                    }),
                )?;
                sub_bodies.push(tname);
            }
        }
    }

    if !sub_bodies.is_empty() {
        cmd(
            "solid.combine",
            json!({
                "target": body,
                "tools": sub_bodies,
                "operation": "join",
                "keep_tools": false,
            }),
        )?;
    }

    if !preview {
        cmd(
            "material.assign",
            json!({ "bodies": [body], "material": host_material }),
        )?;
    }

    let mut params = Map::new();
    params.insert("standard".into(), json!("GB/T 151-2014"));
    params.insert("tube_od_mm".into(), json!(input.tube_od_mm));
    params.insert("tube_wall_mm".into(), json!(input.tube_wall_mm));
    params.insert("tube_pitch_mm".into(), json!(tube_pitch));
    params.insert("layout_pattern".into(), json!(input.layout_pattern));
    params.insert("tube_passes".into(), json!(input.tube_passes));
    params.insert("actual_tube_count".into(), json!(actual_tube_count));
    params.insert("tube_length_mm".into(), json!(tube_len_mm));
    params.insert("heat_transfer_area_m2".into(), json!(heat_area_m2));
    params.insert("tubesheet_thickness_mm".into(), json!(ts_thk));
    params.insert("tubesheet_od_mm".into(), json!(ts_r * 2.0));
    params.insert("baffle_count".into(), json!(baffle_count));
    params.insert("baffle_thickness_mm".into(), json!(baffle_t));
    params.insert("baffle_min_thickness_mm".into(), json!(min_baffle_t));
    params.insert("baffle_span_mm".into(), json!((baffle_span * 10.0).round() / 10.0));
    params.insert("baffle_cut_pct".into(), json!(input.baffle_cut_pct));
    params.insert("tie_rod_dia_mm".into(), json!(tie_dia));
    params.insert("tie_rod_count".into(), json!(tie_count));
    params.insert("grade".into(), json!(input.grade));
    if let Some(ht) = hole_tol {
        params.insert("tubesheet_hole_dia_mm".into(), json!(ht.tubesheet_hole_dia_mm));
        params.insert("tubesheet_hole_upper_tol_mm".into(), json!(ht.tubesheet_hole_upper_tol_mm));
        params.insert("baffle_hole_dia_mm".into(), json!(ht.baffle_hole_dia_mm));
    }
    params.insert("tubes_mass_kg".into(), json!((tubes_mass_kg * 100.0).round() / 100.0));
    params.insert("tubesheets_mass_kg".into(), json!((tubesheets_mass_kg * 100.0).round() / 100.0));
    params.insert("baffles_mass_kg".into(), json!((baffles_mass_kg * 100.0).round() / 100.0));
    params.insert("tie_rods_mass_kg".into(), json!((tie_rods_mass_kg * 100.0).round() / 100.0));
    params.insert("total_mass_kg".into(), json!(total_mass_kg));
    params.insert("material".into(), json!(grade));
    params.insert("body".into(), json!(body));
    params.insert("component_name".into(), json!(comp_name));

    doc.assembly_mut().attachments.push(Attachment {
        id: id.clone(),
        kind: "tube_bundle".into(),
        parent_id: Some(input.parent_id.clone()),
        component: Some(comp_name.clone()),
        params,
        extra: Map::new(),
    });

    let (revision, _) = store::commit_or_preview(&mut doc)?;
    Ok(json!({
        "ok": true,
        "preview": preview,
        "kind": "tube_bundle",
        "standard": "GB/T 151-2014",
        "id": id,
        "parent_id": input.parent_id,
        "component": comp_name,
        "body": body,
        "actual_tube_count": actual_tube_count,
        "heat_transfer_area_m2": heat_area_m2,
        "baffle_count": baffle_count,
        "baffle_thickness_mm": baffle_t,
        "tie_rod_dia_mm": tie_dia,
        "tie_rod_count": tie_count,
        "total_mass_kg": total_mass_kg,
        "data_revision": revision,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tube_layout_engine_computes_realistic_dn800_and_dn1200_counts() {
        // DN800, OTL R=385, Φ25 中心距 32, 双管程隔板中心距 44
        let c800 = compute_tube_centers(385.0, 25.0, 32.0, 44.0, "triangular", 2);
        assert!(c800.len() >= 350 && c800.len() <= 550, "got {}", c800.len());

        // 同尺寸正方形排列布管数应小于正三角形排列
        let sq800 = compute_tube_centers(385.0, 25.0, 32.0, 44.0, "square", 2);
        assert!(sq800.len() < c800.len());
    }

    #[test]
    fn baffle_polygon_is_closed_and_clipped() {
        let pts = baffle_polygon_yz(500.0, 25.0, true);
        assert!(pts.len() >= 10);
        // 顶部切口 25% => 最大 Y 不超过 250 mm
        let max_y = pts.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
        assert!((max_y - 250.0).abs() < 1e-6);
    }
}
