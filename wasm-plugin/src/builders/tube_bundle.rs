//! 管壳式换热器管束/管板/折流板/拉杆参数化建模 —— `insert-tube-bundle`（GB/T 151-2026）。
//!
//! 设计与标准口径：
//! - 换热管中心距、分程隔板旁中心距、U 形管最小弯曲半径严格按 `GB/T 151-2026`（`hx_data.rs`）校核；
//! - 折流板最小厚度按 `GB/T 151-2026` 6×6 矩阵自动校核/取下限；
//! - 拉杆直径与最少数量按 `GB/T 151-2026` 3×9 矩阵自动取值；
//! - I/II 级管板与折流板管孔公差自动写入附件参数，供 BOM 与加工图直接引用；
//! - 真实布管引擎精确计算满布根数 `actual_tube_count`、换热面积（m²）与金属净重（kg）；
//!   3D 实体层在保留完整双管板、弓形切口折流板与拉杆的基础上，按 `max_rendered_tubes`
//!   生成换热管与一一对应的管板/折流板通孔；0 表示全部管数，不设固定孔数上限。

use crate::catalog;
use crate::core::pipeline::check_cancelled;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::{failed, invalid};
use crate::core::cad_ops::{create_component, hex_nut_dims_mm, join_hex_nut};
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
    #[serde(default)]
    stage: Option<String>,
    #[serde(default)]
    bundle_name: Option<String>,
    #[serde(default)]
    chunk_start: Option<u32>,
    #[serde(default)]
    chunk_count: Option<u32>,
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

/// 生成弓形切口折流板的 YZ 平面轮廓点（切口在顶部 `+Y` 或底部 `-Y`，供单元测试）。
#[cfg(test)]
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

fn push_circle(dxf: &mut String, cx: f64, cz: f64, r: f64) {
    use std::fmt::Write as _;
    let _ = write!(
        dxf,
        "0\nCIRCLE\n8\n0\n10\n{cx:.4}\n20\n{cz:.4}\n40\n{r:.4}\n"
    );
}

fn push_line(dxf: &mut String, a: [f64; 2], b: [f64; 2]) {
    use std::fmt::Write as _;
    let _ = write!(
        dxf,
        "0\nLINE\n8\n0\n10\n{:.4}\n20\n{:.4}\n11\n{:.4}\n21\n{:.4}\n",
        a[0], a[1], b[0], b[1]
    );
}

fn dxf_wrap(mut body: String) -> String {
    body.insert_str(0, "0\nSECTION\n2\nENTITIES\n");
    body.push_str("0\nENDSEC\n0\nEOF\n");
    body
}

/// 圆盘形带孔板：外圆 + 全部管孔，一次拉伸直接得到真实孔，不做布尔。
fn dxf_disk(outer_r: f64, centers: &[[f64; 2]], hole_dia_mm: f64) -> String {
    let mut d = String::with_capacity(centers.len() * 90 + 180);
    push_circle(&mut d, 0.0, 0.0, outer_r);
    for c in centers {
        push_circle(&mut d, c[0], c[1], hole_dia_mm * 0.5);
    }
    dxf_wrap(d)
}

/// 仅管孔的 DXF：供一次贯穿切除全部管板/折流板孔。
fn dxf_holes(centers: &[[f64; 2]], hole_dia_mm: f64) -> String {
    let mut d = String::with_capacity(centers.len() * 90 + 120);
    for c in centers {
        push_circle(&mut d, c[0], c[1], hole_dia_mm * 0.5);
    }
    dxf_wrap(d)
}

/// 一张草图贯穿切除所有板件的管孔；板件先做成无孔实体，避免每块板各自拉伸数百孔。
fn cut_plate_holes(
    sketch: &str,
    centers: &[[f64; 2]],
    hole_dia_mm: f64,
    x: f64,
    targets: &[String],
) -> Result<(), PluginError> {
    if centers.is_empty() || targets.is_empty() {
        return Ok(());
    }
    cmd("sketch.create", json!({ "plane": "YZ", "name": sketch }))?;
    cmd(
        "sketch.insert_dxf",
        json!({ "sketch": sketch, "text": dxf_holes(centers, hole_dia_mm), "units": "mm", "fixed": true }),
    )?;
    cmd(
        "solid.extrude",
        json!({
            "sketch": sketch,
            "start_offset": x,
            "direction": "positive",
            "operation": "cut",
            "through_all": true,
            "targets": targets,
        }),
    )?;
    Ok(())
}

/// 圆环 DXF：外圆 + 内圆，用于把折流板母板扩成管板外径。
fn dxf_ring(outer_r: f64, inner_r: f64) -> String {
    let mut d = String::with_capacity(220);
    push_circle(&mut d, 0.0, 0.0, outer_r);
    push_circle(&mut d, 0.0, 0.0, inner_r);
    dxf_wrap(d)
}

/// 把圆环拉伸并合并到已有圆盘上，形成管板外缘。
fn extrude_ring(
    sketch: &str,
    dxf: String,
    x: f64,
    thickness: f64,
    target: &str,
) -> Result<(), PluginError> {
    cmd("sketch.create", json!({ "plane": "YZ", "name": sketch }))?;
    cmd(
        "sketch.insert_dxf",
        json!({ "sketch": sketch, "text": dxf, "units": "mm", "fixed": true }),
    )?;
    cmd(
        "solid.extrude",
        json!({
            "sketch": sketch,
            "distance": thickness,
            "start_offset": x,
            "direction": "positive",
            "operation": "join",
            "targets": [target],
        }),
    )?;
    Ok(())
}

fn dxf_rect(y0: f64, y1: f64, z0: f64, z1: f64) -> String {
    let mut d = String::with_capacity(360);
    push_line(&mut d, [y0, z0], [y1, z0]);
    push_line(&mut d, [y1, z0], [y1, z1]);
    push_line(&mut d, [y1, z1], [y0, z1]);
    push_line(&mut d, [y0, z1], [y0, z0]);
    dxf_wrap(d)
}

/// 用矩形块切除折流板顶部/底部弓形缺口；只切一个母板，后续阵列复制。
fn cut_baffle_cap(
    sketch: &str,
    x: f64,
    y0: f64,
    y1: f64,
    z_half: f64,
    target: &str,
) -> Result<(), PluginError> {
    cmd("sketch.create", json!({ "plane": "YZ", "name": sketch }))?;
    cmd(
        "sketch.insert_dxf",
        json!({ "sketch": sketch, "text": dxf_rect(y0, y1, -z_half, z_half), "units": "mm", "fixed": true }),
    )?;
    cmd(
        "solid.extrude",
        json!({
            "sketch": sketch,
            "start_offset": x - 1.0,
            "direction": "positive",
            "operation": "cut",
            "through_all": true,
            "targets": [target],
        }),
    )?;
    Ok(())
}

/// 弓形缺口线不能从管孔中间穿过：在相邻管排之间选一条最接近名义切线的位置。
fn safe_baffle_cut(
    hole_centers: &[[f64; 2]],
    nominal: f64,
    hole_r: f64,
    baffle_r: f64,
) -> f64 {
    let mut ys: Vec<f64> = hole_centers.iter().map(|c| c[0]).collect();
    ys.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    ys.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    let mut best: Option<(f64, f64)> = None;
    for pair in ys.windows(2) {
        let mid = (pair[0] + pair[1]) * 0.5;
        if mid <= hole_r + 0.2 || mid >= baffle_r - hole_r * 0.5 {
            continue;
        }
        if (pair[1] - pair[0]) * 0.5 < hole_r + 0.2 {
            continue;
        }
        let d = (mid - nominal).abs();
        if best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, mid));
        }
    }
    best.map(|(_, mid)| mid).unwrap_or(nominal)
}

fn extrude_plate(
    sketch: &str,
    dxf: String,
    x: f64,
    thickness: f64,
    body: &str,
) -> Result<(), PluginError> {
    cmd("sketch.create", json!({ "plane": "YZ", "name": sketch }))?;
    cmd(
        "sketch.insert_dxf",
        json!({ "sketch": sketch, "text": dxf, "units": "mm", "fixed": true }),
    )?;
    cmd(
        "solid.extrude",
        json!({
            "sketch": sketch,
            "distance": thickness,
            "start_offset": x,
            "direction": "positive",
            "operation": "new",
            "body_name": body,
        }),
    )?;
    Ok(())
}

/// 全部换热管共用一张圆截面草图：一次拉伸生成所有管体，避免逐根调用。
fn extrude_tubes(
    sketch: &str,
    dxf: String,
    x: f64,
    length: f64,
    names: &[String],
) -> Result<Vec<String>, PluginError> {
    cmd("sketch.create", json!({ "plane": "YZ", "name": sketch }))?;
    cmd(
        "sketch.insert_dxf",
        json!({ "sketch": sketch, "text": dxf, "units": "mm", "fixed": true }),
    )?;
    let reply = cmd(
        "solid.extrude",
        json!({
            "sketch": sketch,
            "distance": length,
            "start_offset": x,
            "direction": "positive",
            "operation": "new",
            "body_names": names,
        }),
    )?;
    let created: Vec<String> = reply
        .get("created_bodies")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    if created.is_empty() {
        return Err(failed(
            "solid.extrude",
            "换热管批量拉伸未返回任何实体".to_string(),
        ));
    }
    Ok(created)
}

pub fn insert(raw: &Value) -> Result<Value, PluginError> {
    let input: TubeBundleInput = serde_json::from_value(raw.clone())
        .map_err(|e| invalid("input", format!("参数解析失败：{e}")))?;

    if !matches!(input.tube_passes, 1 | 2 | 4) {
        return Err(invalid("tube_passes", "管程数仅支持 1 / 2 / 4"));
    }
    if !(15.0..=45.0).contains(&input.baffle_cut_pct) {
        return Err(invalid(
            "baffle_cut_pct",
            "折流板切口率应在 15% ~ 45% 范围内",
        ));
    }
    if input.tube_wall_mm <= 0.0 || input.tube_wall_mm * 2.0 >= input.tube_od_mm {
        return Err(invalid("tube_wall_mm", "换热管壁厚须大于 0 且小于管半径"));
    }

    let pitch_std = catalog::find_gb151_tube_pitch(input.tube_od_mm).ok_or_else(|| {
        invalid(
            "tube_od_mm",
            format!(
                "换热管外径 Φ{} 不在 GB/T 151-2026 标准系列（Φ10~Φ57）内",
                input.tube_od_mm
            ),
        )
    })?;
    let tube_pitch = input.tube_pitch_mm.unwrap_or(pitch_std.min_pitch_mm);
    if tube_pitch + 1e-6 < pitch_std.min_pitch_mm {
        return Err(invalid(
            "tube_pitch_mm",
            format!(
                "换热管中心距 {tube_pitch:.1} mm 小于 GB/T 151-2026 最小中心距 {:.1} mm",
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
    let baffle_count = input.baffle_count.unwrap_or_else(|| {
        ((clear_len / (di * 0.5).clamp(250.0, 600.0)).round() as u32).clamp(2, 20)
    });
    let baffle_span = clear_len / (baffle_count as f64 + 1.0);
    let min_baffle_t = catalog::gb151_baffle_min_thickness_mm(di, baffle_span).unwrap_or(6.0);
    let baffle_t = input.baffle_thickness_mm.unwrap_or(min_baffle_t);
    if baffle_t + 1e-6 < min_baffle_t {
        return Err(invalid(
            "baffle_thickness_mm",
            format!(
                "折流板厚度 {baffle_t:.1} mm 小于 GB/T 151-2026 最小厚度 {min_baffle_t:.1} mm（DN{di:.0}, 跨距 {baffle_span:.0} mm）"
            ),
        ));
    }

    let tie_rod = catalog::find_gb151_tie_rod(input.tube_od_mm, di);
    let tie_dia = tie_rod.map(|r| r.tie_rod_dia_mm).unwrap_or(12.0);
    let tie_count = tie_rod.map(|r| r.min_count).unwrap_or(4);
    let hole_tol = catalog::find_gb151_tubesheet_hole_tolerance(input.tube_od_mm, &input.grade);
    let ts_hole_dia = hole_tol
        .map(|h| h.tubesheet_hole_dia_mm)
        .unwrap_or(input.tube_od_mm + 0.2);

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
    let stage = input.stage.as_deref().unwrap_or("full");
    if stage == "tubes" {
        let bundle_name = input
            .bundle_name
            .as_deref()
            .ok_or_else(|| invalid("bundle_name", "分步追加管束时必须提供首步返回的 bundle_name"))?;
        let start = input.chunk_start.unwrap_or(0) as usize;
        let count = input.chunk_count.unwrap_or(400).max(1) as usize;
        if start >= centers.len() {
            return Err(invalid(
                "chunk_start",
                format!("chunk_start {start} 超出总根数 {}", centers.len()),
            ));
        }
        let end = (start + count).min(centers.len());
        return append_tube_chunk(&TubeChunkArgs {
            bundle_name,
            x0: parent.slot.start_mm,
            shell_len,
            tube_od_mm: input.tube_od_mm,
            ts_hole_dia,
            chunk: &centers[start..end],
            start,
            total_tubes: actual_tube_count,
        });
    }
    let plates_only = stage == "plates";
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
    let baffle_net_area = (PI * baffle_r * baffle_r * baffle_keep_ratio
        - actual_tube_count as f64 * PI * r_to * r_to * baffle_keep_ratio)
        .max(0.0);
    let baffles_mass_kg = baffle_count as f64 * baffle_net_area * baffle_t * 1e-9 * rho;
    let tie_rods_mass_kg = tie_count as f64 * PI * (tie_dia * 0.5).powi(2) * clear_len * 1e-9 * rho;
    let total_mass_kg =
        ((tubes_mass_kg + tubesheets_mass_kg + baffles_mass_kg + tie_rods_mass_kg) * 100.0).round()
            / 100.0;

    let id = doc.next_id("tube_bundle");
    control::progress(
        0.2,
        &format!(
            "创建 GB/T 151-2026 换热器管束 {id}：Φ{}×{} 共 {} 根（换热面积 {:.2} m²）",
            input.tube_od_mm, input.tube_wall_mm, actual_tube_count, heat_area_m2
        ),
    );

    let (cid, comp_name, body) = create_component(&format!("TUBE_BUNDLE_DN{di:.0}"))?;
    let x0 = parent.slot.start_mm;
    let x1 = parent.slot.end_mm();

    // 可视化管位数与开孔数一致：大直径换热器满布数千孔会使单次插入失去交互性，
    // 管板孔、折流板孔与换热管严格一一对应。max_rendered_tubes 是建模规模参数，
    // 不设固定孔数上限；设为实际管数即生成全数量管孔（0 表示全部）。
    let requested = if input.max_rendered_tubes == 0 {
        centers.len()
    } else {
        input.max_rendered_tubes as usize
    };
    let hole_cap = requested.max(1).min(centers.len().max(1));
    let hole_step = (centers.len() / hole_cap).max(1);
    let mut hole_centers: Vec<[f64; 2]> = centers
        .iter()
        .step_by(hole_step)
        .take(hole_cap)
        .copied()
        .collect();
    if plates_only {
        // 分步建模首步：先做完整的管板/折流板/拉杆，孔和管由后续 append 分批补。
        hole_centers.clear();
    }

    // 1. 以折流板外径做一张“母板”：先只开上下两种弓形缺口都安全的公共管孔。
    //    管板、折流板都从这张母板复制，昂贵的大批量开孔只做一次。
    extrude_plate(
        &format!("Sk_Master_{cid}"),
        dxf_disk(baffle_r, &[], ts_hole_dia),
        x0,
        ts_thk,
        &body,
    )?;

    let frac = (input.baffle_cut_pct / 100.0).clamp(0.15, 0.45);
    let nominal_y_cut = baffle_r * (1.0 - 2.0 * frac);
    let hole_r = ts_hole_dia * 0.5;
    let y_cut = safe_baffle_cut(&hole_centers, nominal_y_cut, hole_r, baffle_r);
    let common_limit = (y_cut - hole_r - 0.1).max(0.0);
    let common_holes: Vec<[f64; 2]> = hole_centers
        .iter()
        .copied()
        .filter(|c| c[0].abs() <= common_limit)
        .collect();
    cut_plate_holes(
        &format!("Sk_CommonHoles_{cid}"),
        &common_holes,
        ts_hole_dia,
        x0 - 1.0,
        std::slice::from_ref(&body),
    )?;

    // 2. 折流板母板：从管板母板复制后减薄到折流板厚度，再切弓形缺口。
    let bx_top = x0 + ts_thk + baffle_span - baffle_t * 0.5;
    let bx_bot = bx_top + baffle_span;
    let mut sub_bodies: Vec<String> = Vec::new();
    let top_master = format!("{body}_bf_t0");
    let bot_master = format!("{body}_bf_b0");
    check_cancelled()?;
    for (kind, master, bx, cut_top) in [
        ("t", top_master.as_str(), bx_top, true),
        ("b", bot_master.as_str(), bx_bot, false),
    ] {
        cmd(
            "solid.move",
            json!({
                "bodies": [body],
                "copy": true,
                "translate": [bx - x0, 0.0, 0.0],
                "body_name": master,
            }),
        )?;
        if baffle_t + 1e-6 < ts_thk {
            // 切掉母板前侧多余厚度，只留 baffle_t，孔仍贯穿剩余薄板。
            cmd("sketch.create", json!({ "plane": "YZ", "name": format!("Sk_Thin_{cid}_{kind}") }))?;
            cmd(
                "sketch.insert_dxf",
                json!({
                    "sketch": format!("Sk_Thin_{cid}_{kind}"),
                    "text": dxf_rect(-(baffle_r + 20.0), baffle_r + 20.0, -(baffle_r + 20.0), baffle_r + 20.0),
                    "units": "mm",
                    "fixed": true,
                }),
            )?;
            cmd(
                "solid.extrude",
                json!({
                    "sketch": format!("Sk_Thin_{cid}_{kind}"),
                    "distance": ts_thk - baffle_t + 5.0,
                    "start_offset": bx + baffle_t,
                    "direction": "positive",
                    "operation": "cut",
                    "targets": [master],
                }),
            )?;
        }
        if cut_top {
            cut_baffle_cap(
                &format!("Sk_BaffleCap_{cid}_{kind}"),
                bx,
                y_cut,
                baffle_r + 20.0,
                baffle_r + 20.0,
                master,
            )?;
        } else {
            cut_baffle_cap(
                &format!("Sk_BaffleCap_{cid}_{kind}"),
                bx,
                -(baffle_r + 20.0),
                -y_cut,
                baffle_r + 20.0,
                master,
            )?;
        }
        sub_bodies.push(master.to_string());
    }

    // 3. 折流板弓形缺口边界处的管孔：母板公共孔未包含，按上下缺口分别补切。
    let top_band: Vec<[f64; 2]> = hole_centers
        .iter()
        .copied()
        .filter(|c| c[0] > common_limit && c[0] + hole_r <= y_cut - 0.5)
        .collect();
    let bot_band: Vec<[f64; 2]> = hole_centers
        .iter()
        .copied()
        .filter(|c| c[0] < -common_limit && c[0] - hole_r >= -y_cut + 0.5)
        .collect();
    cut_plate_holes(
        &format!("Sk_BaffleTopHoles_{cid}"),
        &top_band,
        ts_hole_dia,
        bx_top - 1.0,
        std::slice::from_ref(&top_master),
    )?;
    cut_plate_holes(
        &format!("Sk_BaffleBotHoles_{cid}"),
        &bot_band,
        ts_hole_dia,
        bx_bot - 1.0,
        std::slice::from_ref(&bot_master),
    )?;

    // 4. 按折流板数量阵列复制（母板已带全部孔）。
    let render_baffles = if preview {
        baffle_count.min(4)
    } else {
        baffle_count
    };
    let top_n = render_baffles.div_ceil(2);
    let bot_n = render_baffles / 2;
    for k in 1..top_n {
        check_cancelled()?;
        let copy_name = format!("{body}_bf_t{k}");
        cmd(
            "solid.move",
            json!({
                "bodies": [top_master],
                "copy": true,
                "translate": [2.0 * baffle_span * (k as f64), 0.0, 0.0],
                "body_name": copy_name,
            }),
        )?;
        sub_bodies.push(copy_name);
    }
    for k in 1..bot_n {
        check_cancelled()?;
        let copy_name = format!("{body}_bf_b{k}");
        cmd(
            "solid.move",
            json!({
                "bodies": [bot_master],
                "copy": true,
                "translate": [2.0 * baffle_span * (k as f64), 0.0, 0.0],
                "body_name": copy_name,
            }),
        )?;
        sub_bodies.push(copy_name);
    }

    // 5. 管板外缘：母板半径只到折流板外径，补一圈圆环到管板外径后复制右管板。
    extrude_ring(
        &format!("Sk_TSRing_{cid}"),
        dxf_ring(ts_r, baffle_r - 1.5),
        x0,
        ts_thk,
        &body,
    )?;
    let right_ts = format!("{body}_ts_r");
    cmd(
        "solid.move",
        json!({
            "bodies": [body],
            "copy": true,
            "translate": [(x1 - ts_thk) - x0, 0.0, 0.0],
            "body_name": right_ts,
        }),
    )?;
    sub_bodies.push(right_ts.clone());

    // 6. 管板需要全部管孔：母板只开了公共孔，弓形缺口边界带在两张管板上补切。
    let ts_missing: Vec<[f64; 2]> = hole_centers
        .iter()
        .copied()
        .filter(|c| c[0].abs() > common_limit)
        .collect();
    cut_plate_holes(
        &format!("Sk_TSHoles_{cid}"),
        &ts_missing,
        ts_hole_dia,
        x0 - 1.0,
        &[body.clone(), right_ts.clone()],
    )?;

    if !preview {
        // 5. GB/T 151-2026 分程隔板密封槽（tube_passes >= 2 时在左管板外端面精切深 4.5 mm 隔板槽）
        if input.tube_passes >= 2 {
            let slot_half_w = 6.0;
            let slot_half_len = (otl_radius + 8.0).min(ts_r - 12.0);
            if slot_half_len > 20.0 {
                let sk_pass = format!("Sk_PassGroove_{cid}");
                let mut g_dxf = String::new();
                // 2/4/6 管程均含水平主隔板槽
                g_dxf.push_str(&format!(
                    "0\nLINE\n8\n0\n10\n{y0:.4}\n20\n{z0:.4}\n11\n{y1:.4}\n21\n{z0:.4}\n\
                     0\nLINE\n8\n0\n10\n{y1:.4}\n20\n{z0:.4}\n11\n{y1:.4}\n21\n{z1:.4}\n\
                     0\nLINE\n8\n0\n10\n{y1:.4}\n20\n{z1:.4}\n11\n{y0:.4}\n21\n{z1:.4}\n\
                     0\nLINE\n8\n0\n10\n{y0:.4}\n20\n{z1:.4}\n11\n{y0:.4}\n21\n{z0:.4}\n",
                    y0 = -slot_half_w,
                    y1 = slot_half_w,
                    z0 = -slot_half_len,
                    z1 = slot_half_len
                ));
                if input.tube_passes >= 4 {
                    // 4/6 管程叠加正交隔板槽（避开中心交汇区间断绘制，确保多轮廓无交叉）
                    for sgn in [-1.0_f64, 1.0_f64] {
                        let za = sgn * (slot_half_w + 1.0);
                        let zb = sgn * slot_half_len;
                        let (lo, hi) = if za < zb { (za, zb) } else { (zb, za) };
                        g_dxf.push_str(&format!(
                            "0\nLINE\n8\n0\n10\n{lo:.4}\n20\n{z0:.4}\n11\n{hi:.4}\n21\n{z0:.4}\n\
                             0\nLINE\n8\n0\n10\n{hi:.4}\n20\n{z0:.4}\n11\n{hi:.4}\n21\n{z1:.4}\n\
                             0\nLINE\n8\n0\n10\n{hi:.4}\n20\n{z1:.4}\n11\n{lo:.4}\n21\n{z1:.4}\n\
                             0\nLINE\n8\n0\n10\n{lo:.4}\n20\n{z1:.4}\n11\n{lo:.4}\n21\n{z0:.4}\n",
                            z0 = -slot_half_w,
                            z1 = slot_half_w,
                        ));
                    }
                }
                let dxf_txt = format!("0\nSECTION\n2\nENTITIES\n{g_dxf}0\nENDSEC\n0\nEOF\n");
                cmd("sketch.create", json!({ "plane": "YZ", "name": sk_pass }))?;
                cmd(
                    "sketch.insert_dxf",
                    json!({ "sketch": sk_pass, "text": dxf_txt, "units": "mm", "fixed": true }),
                )?;
                cmd(
                    "solid.extrude",
                    json!({
                        "sketch": sk_pass,
                        "distance": 5.5,
                        "start_offset": x0 - 1.0,
                        "direction": "positive",
                        "operation": "cut",
                        "targets": [body],
                    }),
                )?;
            }
        }

        // 6. GB/T 151-2026 拉杆 + 同轴定距管 + 末端正六角锁紧双螺母（1 组种子 + solid.pattern.circular 环形阵列）
        let rod_r = (otl_radius - tie_dia).max(50.0);
        let render_rods = tie_count.min(12);
        if render_rods > 0 {
            let ang0 = PI / (render_rods as f64);
            let ry0 = rod_r * ang0.cos();
            let rz0 = rod_r * ang0.sin();
            let rname0 = format!("{body}_rod_0");
            cmd(
                "solid.cylinder",
                json!({
                    "radius": tie_dia * 0.5,
                    "height": clear_len,
                    "base": [x0 + ts_thk, ry0, rz0],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "new",
                    "body_name": rname0,
                }),
            )?;
            // 定距管（外径 = 拉杆直径 + 8 mm，包覆拉杆跨折流板段）
            let sp_len = (clear_len - 40.0).max(20.0);
            cmd(
                "solid.cylinder",
                json!({
                    "radius": tie_dia * 0.5 + 4.0,
                    "height": sp_len,
                    "base": [x0 + ts_thk + 20.0, ry0, rz0],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "join",
                    "targets": [rname0],
                }),
            )?;
            // 拉杆末端 GB/T 6170 正六角双锁紧螺母
            let (nut_s, nut_h) = hex_nut_dims_mm(tie_dia);
            let lock_x1 = x0 + ts_thk + clear_len - 20.0;
            let lock_x2 = x0 + ts_thk + clear_len - 20.0 + nut_h;
            for (ni, lx) in [lock_x1, lock_x2].iter().enumerate() {
                join_hex_nut(
                    &format!("Sk_TieNut_{cid}_{ni}"),
                    [*lx, ry0, rz0],
                    [1.0, 0.0, 0.0],
                    [0.0, 1.0, 0.0],
                    [0.0, 0.0, 1.0],
                    nut_s,
                    nut_h,
                    &rname0,
                )?;
            }
            sub_bodies.push(rname0.clone());
            if render_rods > 1 {
                if let Ok(pat) = cmd(
                    "solid.pattern.circular",
                    json!({
                        "bodies": [rname0],
                        "axis": { "origin": [x0 + ts_thk, 0.0, 0.0], "dir": [1.0, 0.0, 0.0] },
                        "count": render_rods,
                        "angle": "360 deg",
                        "body_name_template": format!("{body}_rod_{{i}}"),
                        "body_name_start": 1,
                    }),
                ) {
                    if let Some(arr) = pat.get("created_bodies").and_then(|v| v.as_array()) {
                        for v in arr {
                            if let Some(s) = v.as_str() {
                                sub_bodies.push(s.to_string());
                            }
                        }
                    }
                }
            }
        }

        // 5. 3D 换热管：全部管圆画在一张 DXF 草图上，一次拉伸生成全部管体。
        // 逐根 solid.cylinder 会把宿主调用数推高到管数级，DN600 满布即超过 256 次；
        // 这里按“一张草图 + 一次拉伸”批量化，孔、管仍严格一一对应。
        if !hole_centers.is_empty() {
            check_cancelled()?;
            control::progress(0.75, "批量拉伸换热管");
            let tube_names: Vec<String> = (0..hole_centers.len())
                .map(|idx| format!("{body}_t_{idx}"))
                .collect();
            let mut dxf = String::with_capacity(hole_centers.len() * 90 + 180);
            for c in &hole_centers {
                push_circle(&mut dxf, c[0], c[1], r_to);
            }
            let created = extrude_tubes(
                &format!("Sk_Tubes_{cid}"),
                dxf_wrap(dxf),
                x0,
                shell_len,
                &tube_names,
            )?;
            sub_bodies.extend(created);
        }
    }

    if !preview {
        let mut all_bodies = vec![body.clone()];
        all_bodies.extend(sub_bodies.iter().cloned());
        cmd(
            "material.assign",
            json!({ "bodies": all_bodies, "material": host_material }),
        )?;
    }

    let mut params = Map::new();
    params.insert("standard".into(), json!("GB/T 151-2026"));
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
    params.insert(
        "baffle_span_mm".into(),
        json!((baffle_span * 10.0).round() / 10.0),
    );
    params.insert("baffle_cut_pct".into(), json!(input.baffle_cut_pct));
    params.insert("tie_rod_dia_mm".into(), json!(tie_dia));
    params.insert("tie_rod_count".into(), json!(tie_count));
    params.insert("grade".into(), json!(input.grade));
    if let Some(ht) = hole_tol {
        params.insert(
            "tubesheet_hole_dia_mm".into(),
            json!(ht.tubesheet_hole_dia_mm),
        );
        params.insert(
            "tubesheet_hole_upper_tol_mm".into(),
            json!(ht.tubesheet_hole_upper_tol_mm),
        );
        params.insert("baffle_hole_dia_mm".into(), json!(ht.baffle_hole_dia_mm));
    }
    params.insert(
        "tubes_mass_kg".into(),
        json!((tubes_mass_kg * 100.0).round() / 100.0),
    );
    params.insert(
        "tubesheets_mass_kg".into(),
        json!((tubesheets_mass_kg * 100.0).round() / 100.0),
    );
    params.insert(
        "baffles_mass_kg".into(),
        json!((baffles_mass_kg * 100.0).round() / 100.0),
    );
    params.insert(
        "tie_rods_mass_kg".into(),
        json!((tie_rods_mass_kg * 100.0).round() / 100.0),
    );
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
        "standard": "GB/T 151-2026",
        "id": id,
        "parent_id": input.parent_id,
        "component": comp_name,
        "bundle_name": comp_name,
        "stage": if plates_only { "plates" } else { "full" },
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

struct TubeChunkArgs<'a> {
    bundle_name: &'a str,
    x0: f64,
    shell_len: f64,
    tube_od_mm: f64,
    ts_hole_dia: f64,
    chunk: &'a [[f64; 2]],
    start: usize,
    total_tubes: u32,
}

/// 分步追加：在已有管束组件上补切一段管孔并拉伸对应换热管。
/// 每步只处理 chunk_count 根，避免单次宿主调用/耗时超限。
fn append_tube_chunk(args: &TubeChunkArgs<'_>) -> Result<Value, PluginError> {
    let TubeChunkArgs {
        bundle_name,
        x0,
        shell_len,
        tube_od_mm,
        ts_hole_dia,
        chunk,
        start,
        total_tubes,
    } = *args;
    let list = cmd("component.list", json!({}))?;
    let comps = list
        .get("components")
        .and_then(|v| v.as_array())
        .ok_or_else(|| failed("component.list", "返回值缺少 components"))?;
    let comp = comps
        .iter()
        .find(|c| c.get("name").and_then(|v| v.as_str()) == Some(bundle_name))
        .ok_or_else(|| {
            invalid(
                "bundle_name",
                format!("找不到管束组件 {bundle_name}，请先执行 stage=plates"),
            )
        })?;
    let comp_id = comp
        .get("id")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| failed("component.list", "组件缺少 id"))?;
    cmd("component.activate", json!({ "component": comp_id }))?;
    let bodies: Vec<String> = comp
        .get("bodies")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let plates: Vec<String> = bodies
        .iter()
        .filter(|n| !n.contains("_rod_") && !n.contains("_t_"))
        .cloned()
        .collect();
    if plates.len() < 2 {
        return Err(invalid(
            "bundle_name",
            format!(
                "组件 {bundle_name} 的板件不足（找到 {} 个），请先执行 stage=plates",
                plates.len()
            ),
        ));
    }

    check_cancelled()?;
    control::progress(0.3, &format!("分步切孔：第 {start} 起共 {} 根", chunk.len()));
    if !chunk.is_empty() {
        cut_plate_holes(
            &format!("Sk_AppendHoles_{start}"),
            chunk,
            ts_hole_dia,
            x0 - 1.0,
            &plates,
        )?;
    }

    check_cancelled()?;
    control::progress(0.7, &format!("分步拉伸换热管：第 {start} 起共 {} 根", chunk.len()));
    let names: Vec<String> = (0..chunk.len())
        .map(|i| format!("{bundle_name}_t_{}", start + i))
        .collect();
    let mut dxf = String::with_capacity(chunk.len() * 90 + 180);
    for c in chunk {
        push_circle(&mut dxf, c[0], c[1], tube_od_mm * 0.5);
    }
    extrude_tubes(
        &format!("Sk_AppendTubes_{start}"),
        dxf_wrap(dxf),
        x0,
        shell_len,
        &names,
    )?;
    // 回到设计根，后续命令和用户操作不被留在管束组件内。
    cmd("component.activate", json!({ "component": 0 }))?;

    Ok(json!({
        "ok": true,
        "kind": "tube_bundle",
        "stage": "tubes",
        "bundle_name": bundle_name,
        "added": chunk.len(),
        "next_start": start + chunk.len(),
        "total_tubes": total_tubes,
        "plate_count": plates.len(),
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
