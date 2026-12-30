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
    #[serde(default = "default_tubesheet_style")]
    tubesheet_style: String,
    #[serde(default = "default_flange_pn_mpa")]
    flange_pn_mpa: f64,
    #[serde(default)]
    tubesheet_thickness_mm: Option<f64>,
    #[serde(default)]
    tube_projection_mm: Option<f64>,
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
fn default_tubesheet_style() -> String {
    "non_flanged".into()
}
fn default_flange_pn_mpa() -> f64 {
    1.6
}
fn default_baffle_cut() -> f64 {
    25.0
}

/// GB/T 151-2026 表 7-27 机械胀接换热管管头默认伸出长度（mm）：
/// d ≤ 25 → 3 mm，30 ~ 38 → 4 mm，45 ~ 57 → 5 mm（平齐焊传 0）。
pub fn gb151_default_tube_projection_mm(tube_od_mm: f64) -> f64 {
    if tube_od_mm <= 25.0 + 1e-6 {
        3.0
    } else if tube_od_mm <= 38.0 + 1e-6 {
        4.0
    } else {
        5.0
    }
}

/// GB/T 151-2026 附录 L.2 图 L-1 延长部分兼作法兰管板的外径与螺栓孔参数（优先查 NB/T 47022/47021）。
/// 返回 `(flange_od_mm, bolt_circle_mm, bolt_hole_mm, bolt_count)`。
pub fn flanged_tubesheet_spec(di_mm: f64, shell_t_mm: f64, pn_mpa: f64) -> (f64, f64, f64, u32) {
    if let Some(vf) = catalog::vessel_flange_dims("NB/T 47022-2012", pn_mpa, di_mm)
        .or_else(|| catalog::vessel_flange_dims("NB/T 47021-2012", pn_mpa, di_mm))
        .or_else(|| catalog::vessel_flange_dims("NB/T 47022-2012", 1.6, di_mm))
    {
        return (vf.od_mm, vf.bolt_circle_mm, vf.bolt_hole_mm, vf.bolt_count);
    }
    let od = di_mm + 2.0 * shell_t_mm + 160.0;
    let bc = od - 56.0;
    let n = (((di_mm / 80.0).ceil() as u32) * 4).clamp(12, 48);
    (od, bc, 23.0, n)
}
fn default_grade() -> String {
    "I".into()
}
fn default_max_render() -> u32 {
    0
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

/// 弓形缺口切去面积（mm²）：圆盘半径 `r`，弦切线距圆心 `y_cut`（≥0）。
fn circular_segment_area_mm2(r: f64, y_cut: f64) -> f64 {
    if r <= 0.0 {
        return 0.0;
    }
    let d = y_cut.clamp(-r, r);
    r * r * (d / r).acos() - d * (r * r - d * d).max(0.0).sqrt()
}

/// 单块弓形折流板精确净面积（mm²）：完整圆盘减去弓形缺口面积，再扣除实际落板管孔面积。
fn baffle_net_area_mm2(
    baffle_r: f64,
    y_cut: f64,
    centers: &[[f64; 2]],
    hole_r: f64,
    cut_top: bool,
) -> f64 {
    let gross = (PI * baffle_r * baffle_r - circular_segment_area_mm2(baffle_r, y_cut)).max(0.0);
    let hole_count = centers
        .iter()
        .filter(|c| {
            if cut_top {
                c[0] + hole_r <= y_cut - 0.5
            } else {
                c[0] - hole_r >= -y_cut + 0.5
            }
        })
        .count();
    (gross - hole_count as f64 * PI * hole_r * hole_r).max(0.0)
}

/// 单根拉杆组件（拉杆 + 空心定距管 + 末端双六角锁紧螺母）的金属体积（mm³）。
fn tie_rod_assembly_volume_mm3(
    tie_dia: f64,
    clear_len: f64,
    tie_la: f64,
    sp_ri: f64,
    sp_ro: f64,
    sp_len: f64,
) -> f64 {
    let rod_r = tie_dia * 0.5;
    let rod_vol = PI * rod_r * rod_r * (clear_len + tie_la);
    let spacer_vol = PI * (sp_ro * sp_ro - sp_ri * sp_ri).max(0.0) * sp_len;
    let (nut_s, nut_h) = hex_nut_dims_mm(tie_dia);
    let hex_area = 0.866_025_403_784_438_6 * nut_s * nut_s;
    let nuts_vol = 2.0 * (hex_area - PI * rod_r * rod_r).max(0.0) * nut_h;
    rod_vol + spacer_vol + nuts_vol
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

    let is_flanged_ts = input.tubesheet_style.trim().eq_ignore_ascii_case("flanged");
    if !is_flanged_ts && !input.tubesheet_style.trim().eq_ignore_ascii_case("non_flanged") {
        return Err(invalid(
            "tubesheet_style",
            "管板型式仅支持 non_flanged（不兼作法兰，图 L-2）或 flanged（延长部分兼作法兰，图 L-1）",
        ));
    }
    let tube_proj = input
        .tube_projection_mm
        .unwrap_or_else(|| gb151_default_tube_projection_mm(input.tube_od_mm));
    if !(0.0..=5.0).contains(&tube_proj) {
        return Err(invalid(
            "tube_projection_mm",
            "GB/T 151-2026 §7.6.2.9：换热管管头露出管板端面长度应在 0 ~ 5 mm 范围内",
        ));
    }

    let tie_rod = catalog::find_gb151_tie_rod(input.tube_od_mm, di);
    let tie_dia = tie_rod.map(|r| r.tie_rod_dia_mm).unwrap_or(12.0);
    let tie_count = tie_rod.map(|r| r.min_count).unwrap_or(4);
    let tie_la = tie_rod
        .map(|r| r.thread_depth_la_mm)
        .unwrap_or(16.0)
        .min(ts_thk * 0.65);
    let hole_tol = catalog::find_gb151_tubesheet_hole_tolerance(input.tube_od_mm, &input.grade, baffle_span);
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
    let grade = input.material.as_deref().unwrap_or("S30408");
    let host_material = catalog::host_material(grade)?;
    let is_vertical = doc
        .assembly()
        .map(|a| a.orientation.eq_ignore_ascii_case("vertical"))
        .unwrap_or(false);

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
            x0: parent.slot.start_mm - tube_proj,
            shell_len: shell_len + 2.0 * tube_proj,
            tube_od_mm: input.tube_od_mm,
            tube_wall_mm: input.tube_wall_mm,
            ts_hole_dia,
            chunk: &centers[start..end],
            start,
            total_tubes: actual_tube_count,
            is_vertical,
            host_material,
        });
    }
    let plates_only = stage == "plates";
    let tube_len_mm = shell_len + 2.0 * tube_proj;
    let heat_area_m2 =
        (actual_tube_count as f64 * PI * input.tube_od_mm * tube_len_mm * 1e-6 * 100.0).round()
            / 100.0;

    let rho = catalog::density_kg_m3(grade);
    let preview = store::is_preview();
    if !preview && !plates_only && input.max_rendered_tubes == 0 && centers.len() > 400 {
        return Err(invalid(
            "stage",
            format!(
                "当前满布换热管共 {} 根（超过单次全量建模安全阈值 400 根），请改用两阶段分步建模：先传 stage=\"plates\" 生成管板/折流板/拉杆，再按每批 300~400 根传 stage=\"tubes\" 追加换热管；或显式指定 max_rendered_tubes 抽样渲染",
                centers.len()
            ),
        ));
    }

    // 管板外径：不兼作法兰型取壳体内径 di/2（贴合壳体内壁，消除筒壁重叠）；
    // 兼作法兰型按 NB/T 47022/47021 查标准法兰外径并配螺栓孔。
    let flange_spec = is_flanged_ts.then(|| flanged_tubesheet_spec(di, shell_t, input.flange_pn_mpa));
    let ts_r = flange_spec.map(|(od, _, _, _)| od * 0.5).unwrap_or(di * 0.5);
    let flange_bolt_area = flange_spec
        .map(|(_, _, bh, bn)| bn as f64 * PI * (bh * 0.5).powi(2))
        .unwrap_or(0.0);

    // 工程净重计算（换热管 + 双管板扣孔 + 弓形折流板精确弓形与落板孔 + 拉杆/空心定距管/双锁紧螺母）
    let r_to = input.tube_od_mm * 0.5;
    let r_ti = (r_to - input.tube_wall_mm).max(0.0);
    let hole_r = ts_hole_dia * 0.5;
    let tubes_mass_kg =
        actual_tube_count as f64 * PI * (r_to * r_to - r_ti * r_ti) * tube_len_mm * 1e-9 * rho;
    let ts_net_area = (PI * ts_r * ts_r
        - actual_tube_count as f64 * PI * hole_r * hole_r
        - flange_bolt_area)
        .max(0.0);
    let tubesheets_mass_kg = 2.0 * ts_net_area * ts_thk * 1e-9 * rho;
    let baffle_r = (di * 0.5 - 2.0).max(50.0);
    let frac = (input.baffle_cut_pct / 100.0).clamp(0.15, 0.45);
    let nominal_y_cut = baffle_r * (1.0 - 2.0 * frac);
    let calc_y_cut = safe_baffle_cut(&centers, nominal_y_cut, hole_r, baffle_r);
    let top_baffle_cnt = baffle_count.div_ceil(2);
    let bot_baffle_cnt = baffle_count / 2;
    let top_baffle_area = baffle_net_area_mm2(baffle_r, calc_y_cut, &centers, hole_r, true);
    let bot_baffle_area = baffle_net_area_mm2(baffle_r, calc_y_cut, &centers, hole_r, false);
    let baffles_mass_kg = (top_baffle_cnt as f64 * top_baffle_area
        + bot_baffle_cnt as f64 * bot_baffle_area)
        * baffle_t
        * 1e-9
        * rho;
    let sp_ri = tie_dia * 0.5 + 1.0;
    let sp_ro = tie_dia * 0.5 + 4.0;
    let sp_len = (clear_len - 40.0).max(20.0);
    let tie_rods_mass_kg = tie_count as f64
        * tie_rod_assembly_volume_mm3(tie_dia, clear_len, tie_la, sp_ri, sp_ro, sp_len)
        * 1e-9
        * rho;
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

    // 可视化管位数与开孔数严格一一对应：默认 max_rendered_tubes = 0 即按真实满布根数
    // 全量生成管板孔、折流板孔与换热管；仅交互预览阶段（preview=true）在未显式指定
    // 管数时抽样 24 根以保证拖拽响应流畅，正式提交不受限制。
    let requested = if input.max_rendered_tubes == 0 {
        if preview {
            centers.len().min(24)
        } else {
            centers.len()
        }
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
        &format!("草图_管束母图_{cid}"),
        dxf_disk(baffle_r, &[], ts_hole_dia),
        x0,
        ts_thk,
        &body,
    )?;

    let y_cut = if hole_centers.len() == centers.len() {
        calc_y_cut
    } else {
        safe_baffle_cut(&hole_centers, nominal_y_cut, hole_r, baffle_r)
    };
    let common_limit = (y_cut - hole_r - 0.1).max(0.0);
    let common_holes: Vec<[f64; 2]> = hole_centers
        .iter()
        .copied()
        .filter(|c| c[0].abs() <= common_limit)
        .collect();
    cut_plate_holes(
        &format!("草图_公共管孔_{cid}"),
        &common_holes,
        ts_hole_dia,
        x0 - 1.0,
        std::slice::from_ref(&body),
    )?;

    // 2. 折流板母板：从管板母板复制后减薄到折流板厚度，再切弓形缺口。
    let bx_top = x0 + ts_thk + baffle_span - baffle_t * 0.5;
    let bx_bot = bx_top + baffle_span;
    let mut sub_bodies: Vec<String> = Vec::new();
    let top_master = format!("{body}_上缺折流板0");
    let bot_master = format!("{body}_下缺折流板0");
    check_cancelled()?;
    for (kind, master, bx, cut_top) in [
        ("上缺", top_master.as_str(), bx_top, true),
        ("下缺", bot_master.as_str(), bx_bot, false),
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
            cmd("sketch.create", json!({ "plane": "YZ", "name": format!("草图_折流板轮廓_{cid}_{kind}") }))?;
            cmd(
                "sketch.insert_dxf",
                json!({
                    "sketch": format!("草图_折流板轮廓_{cid}_{kind}"),
                    "text": dxf_rect(-(baffle_r + 20.0), baffle_r + 20.0, -(baffle_r + 20.0), baffle_r + 20.0),
                    "units": "mm",
                    "fixed": true,
                }),
            )?;
            cmd(
                "solid.extrude",
                json!({
                    "sketch": format!("草图_折流板轮廓_{cid}_{kind}"),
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
                &format!("草图_折流板封口_{cid}_{kind}"),
                bx,
                y_cut,
                baffle_r + 20.0,
                baffle_r + 20.0,
                master,
            )?;
        } else {
            cut_baffle_cap(
                &format!("草图_折流板封口_{cid}_{kind}"),
                bx,
                -(baffle_r + 20.0),
                -y_cut,
                baffle_r + 20.0,
                master,
            )?;
        }
        sub_bodies.push(master.to_string());
    }

    // 3. 折流板非缺口侧及缺口边界处的管孔：母板公共孔未包含，按上下缺口分别补切。
    let top_band: Vec<[f64; 2]> = hole_centers
        .iter()
        .copied()
        .filter(|c| c[0].abs() > common_limit && c[0] + hole_r <= y_cut - 0.5)
        .collect();
    let bot_band: Vec<[f64; 2]> = hole_centers
        .iter()
        .copied()
        .filter(|c| c[0].abs() > common_limit && c[0] - hole_r >= -y_cut + 0.5)
        .collect();
    cut_plate_holes(
        &format!("草图_折流板上孔_{cid}"),
        &top_band,
        ts_hole_dia,
        bx_top - 1.0,
        std::slice::from_ref(&top_master),
    )?;
    cut_plate_holes(
        &format!("草图_折流板下孔_{cid}"),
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
        let copy_name = format!("{body}_上缺折流板{k}");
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
        let copy_name = format!("{body}_下缺折流板{k}");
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
        &format!("草图_管板环_{cid}"),
        dxf_ring(ts_r, baffle_r - 1.5),
        x0,
        ts_thk,
        &body,
    )?;
    let right_ts = format!("{body}_右管板");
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
        &format!("草图_管板管孔_{cid}"),
        &ts_missing,
        ts_hole_dia,
        x0 - 1.0,
        &[body.clone(), right_ts.clone()],
    )?;

    if !preview {
        // 5a. GB/T 151-2026 附录 L.2 兼作法兰型管板：一次贯穿切除左右管板外延环全部法兰螺栓孔
        if let Some((_, bc_dia, bh_dia, bn)) = flange_spec {
            if bn > 0 && bh_dia > 2.0 {
                let bc_r = bc_dia * 0.5;
                let bolt_centers: Vec<[f64; 2]> = (0..bn)
                    .map(|k| {
                        let ang = 2.0 * PI * (k as f64 + 0.5) / (bn as f64);
                        [bc_r * ang.cos(), bc_r * ang.sin()]
                    })
                    .collect();
                cut_plate_holes(
                    &format!("草图_管板法兰孔_{cid}"),
                    &bolt_centers,
                    bh_dia,
                    x0 - 1.0,
                    &[body.clone(), right_ts.clone()],
                )?;
            }
        }

        // 5b. GB/T 151-2026 §7.5.3.2 分程隔板密封槽（槽宽 12 mm ∈ [8,14]，净深 4.5 mm ≥ 4 mm）
        if input.tube_passes >= 2 {
            let slot_half_w = 6.0;
            let slot_half_len = (otl_radius + 8.0).min(di * 0.5 - 10.0);
            if slot_half_len > 20.0 {
                let sk_pass = format!("草图_左分程槽_{cid}");
                let mut g_dxf = String::new();
                // 2/4 管程均含水平主隔板槽
                let horiz_rect = format!(
                    "0\nLINE\n8\n0\n10\n{y0:.4}\n20\n{z0:.4}\n11\n{y1:.4}\n21\n{z0:.4}\n\
                     0\nLINE\n8\n0\n10\n{y1:.4}\n20\n{z0:.4}\n11\n{y1:.4}\n21\n{z1:.4}\n\
                     0\nLINE\n8\n0\n10\n{y1:.4}\n20\n{z1:.4}\n11\n{y0:.4}\n21\n{z1:.4}\n\
                     0\nLINE\n8\n0\n10\n{y0:.4}\n20\n{z1:.4}\n11\n{y0:.4}\n21\n{z0:.4}\n",
                    y0 = -slot_half_w,
                    y1 = slot_half_w,
                    z0 = -slot_half_len,
                    z1 = slot_half_len
                );
                g_dxf.push_str(&horiz_rect);
                if input.tube_passes >= 4 {
                    // 4 管程前端左管板叠加正交隔板槽（避开中心交汇区间断绘制，确保多轮廓无交叉）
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

                // 4 管程按 GB/T 151-2026 图 7-12 同步在右管板（返回端）外端面切出水平分程隔板槽
                if input.tube_passes >= 4 {
                    let sk_pass_r = format!("草图_右分程槽_{cid}");
                    let dxf_r = format!("0\nSECTION\n2\nENTITIES\n{horiz_rect}0\nENDSEC\n0\nEOF\n");
                    cmd("sketch.create", json!({ "plane": "YZ", "name": sk_pass_r }))?;
                    cmd(
                        "sketch.insert_dxf",
                        json!({ "sketch": sk_pass_r, "text": dxf_r, "units": "mm", "fixed": true }),
                    )?;
                    cmd(
                        "solid.extrude",
                        json!({
                            "sketch": sk_pass_r,
                            "distance": 5.5,
                            "start_offset": x1 - 4.5,
                            "direction": "positive",
                            "operation": "cut",
                            "targets": [right_ts],
                        }),
                    )?;
                }
            }
        }

        // 6. GB/T 151-2026 §7.5.2 图 7-16 左管板拉杆盲孔（孔径 d0+1.0，深 La）+ 拉杆/定距管/双锁紧螺母
        let rod_r = (otl_radius - tie_dia).max(50.0);
        let render_rods = tie_count.min(12);
        if render_rods > 0 {
            let rod_centers: Vec<[f64; 2]> = (0..render_rods)
                .map(|k| {
                    let ang = PI / (render_rods as f64) + 2.0 * PI * (k as f64) / (render_rods as f64);
                    [rod_r * ang.cos(), rod_r * ang.sin()]
                })
                .collect();
            if tie_la >= 4.0 {
                let sk_tr_holes = format!("草图_拉杆孔_{cid}");
                cmd("sketch.create", json!({ "plane": "YZ", "name": sk_tr_holes }))?;
                cmd(
                    "sketch.insert_dxf",
                    json!({
                        "sketch": sk_tr_holes,
                        "text": dxf_holes(&rod_centers, tie_dia + 1.0),
                        "units": "mm",
                        "fixed": true
                    }),
                )?;
                cmd(
                    "solid.extrude",
                    json!({
                        "sketch": sk_tr_holes,
                        "distance": tie_la + 1.0,
                        "start_offset": x0 + ts_thk - tie_la,
                        "direction": "positive",
                        "operation": "cut",
                        "targets": [body],
                    }),
                )?;
            }
            let ry0 = rod_centers[0][0];
            let rz0 = rod_centers[0][1];
            let rname0 = format!("{body}_拉杆_0");
            cmd(
                "solid.cylinder",
                json!({
                    "radius": tie_dia * 0.5,
                    "height": clear_len + tie_la,
                    "base": [x0 + ts_thk - tie_la, ry0, rz0],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "new",
                    "body_name": rname0,
                }),
            )?;
            // 空心定距管（内径 = 拉杆直径 + 2 mm 留 1 mm 径向间隙，外径 = 拉杆直径 + 8 mm，独立实体）
            let sp_name0 = format!("{body}_定距管_0");
            extrude_plate(
                &format!("草图_定距管_{cid}"),
                dxf_hollow_tubes(&[[ry0, rz0]], sp_ro, sp_ri),
                x0 + ts_thk + 20.0,
                sp_len,
                &sp_name0,
            )?;
            // 拉杆末端 GB/T 6170 正六角双锁紧螺母
            let (nut_s, nut_h) = hex_nut_dims_mm(tie_dia);
            let lock_x1 = x0 + ts_thk + clear_len - 20.0;
            let lock_x2 = x0 + ts_thk + clear_len - 20.0 + nut_h;
            for (ni, lx) in [lock_x1, lock_x2].iter().enumerate() {
                join_hex_nut(
                    &format!("草图_拉杆螺母_{cid}_{ni}"),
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
            sub_bodies.push(sp_name0.clone());
            if render_rods > 1 {
                for (src_body, tmpl) in [
                    (rname0.as_str(), format!("{body}_拉杆_{{i}}")),
                    (sp_name0.as_str(), format!("{body}_定距管_{{i}}")),
                ] {
                    if let Ok(pat) = cmd(
                        "solid.pattern.circular",
                        json!({
                            "bodies": [src_body],
                            "axis": { "origin": [x0 + ts_thk, 0.0, 0.0], "dir": [1.0, 0.0, 0.0] },
                            "count": render_rods,
                            "angle": "360 deg",
                            "body_name_template": tmpl,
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
        }

        // 7. 3D 空心换热管：全部管同心双圆画在一张 DXF 草图上一次拉伸，两端伸出管板端面 tube_proj
        if !hole_centers.is_empty() {
            check_cancelled()?;
            control::progress(0.75, "批量拉伸空心换热管");
            let tube_names: Vec<String> = (0..hole_centers.len())
                .map(|idx| format!("{body}_换热管_{idx}"))
                .collect();
            let created = extrude_tubes(
                &format!("草图_换热管_{cid}"),
                dxf_hollow_tubes(&hole_centers, r_to, r_ti),
                x0 - tube_proj,
                tube_len_mm,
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
    params.insert("rendered_tube_count".into(), json!(hole_centers.len()));
    params.insert("tube_length_mm".into(), json!(tube_len_mm));
    params.insert("tube_projection_mm".into(), json!(tube_proj));
    params.insert("heat_transfer_area_m2".into(), json!(heat_area_m2));
    params.insert(
        "tubesheet_style".into(),
        json!(if is_flanged_ts { "flanged" } else { "non_flanged" }),
    );
    params.insert("tubesheet_thickness_mm".into(), json!(ts_thk));
    params.insert("tubesheet_od_mm".into(), json!(ts_r * 2.0));
    if let Some((_, bc_dia, bh_dia, bn)) = flange_spec {
        params.insert("flange_pn_mpa".into(), json!(input.flange_pn_mpa));
        params.insert("flange_bolt_circle_mm".into(), json!(bc_dia));
        params.insert("flange_bolt_hole_mm".into(), json!(bh_dia));
        params.insert("flange_bolt_count".into(), json!(bn));
    }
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
    if !sub_bodies.is_empty() {
        params.insert("sub_bodies".into(), json!(sub_bodies));
    }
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
        "rendered_tube_count": hole_centers.len(),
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
    tube_wall_mm: f64,
    ts_hole_dia: f64,
    chunk: &'a [[f64; 2]],
    start: usize,
    total_tubes: u32,
    is_vertical: bool,
    host_material: &'a str,
}

/// 空心换热管批量 DXF：每根管同心绘制外圆 r_to 与内圆 r_ti，一次拉伸即成空心圆管。
fn dxf_hollow_tubes(centers: &[[f64; 2]], r_to: f64, r_ti: f64) -> String {
    let mut dxf = String::with_capacity(centers.len() * 180 + 180);
    for c in centers {
        push_circle(&mut dxf, c[0], c[1], r_to);
        if r_ti > 0.1 && r_ti + 0.1 < r_to {
            push_circle(&mut dxf, c[0], c[1], r_ti);
        }
    }
    dxf_wrap(dxf)
}

/// 分步追加：在已有管束组件上补切一段管孔并拉伸对应空心换热管。
/// 每步只处理 chunk_count 根，避免单次宿主调用/耗时超限。
fn append_tube_chunk(args: &TubeChunkArgs<'_>) -> Result<Value, PluginError> {
    let TubeChunkArgs {
        bundle_name,
        x0,
        shell_len,
        tube_od_mm,
        tube_wall_mm,
        ts_hole_dia,
        chunk,
        start,
        total_tubes,
        is_vertical,
        host_material,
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
        .filter(|n| {
            !n.contains("_拉杆_")
                && !n.contains("_定距管_")
                && !n.contains("_换热管_")
                && !n.contains("_rod_")
                && !n.contains("_sp_")
                && !n.contains("_t_")
        })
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

    // 立式管束的板件在 stage=plates 末尾已绕 Y 轴旋转 -90° 至 +Z 轴；
    // 追加批次时临时将板件转回标准 +X 卧式坐标完成精确开孔与拉管，再与新增管体一同转回 +Z 轴，
    // 既保证与已有板件严格对孔，又避免外层对整组件做二次 -90° 旋转。
    if is_vertical {
        cmd(
            "solid.move",
            json!({
                "bodies": plates,
                "origin": [0.0, 0.0, 0.0],
                "axis": [0.0, 1.0, 0.0],
                "angle": 90.0,
            }),
        )?;
    }

    check_cancelled()?;
    control::progress(0.3, &format!("分步切孔：第 {start} 起共 {} 根", chunk.len()));
    if !chunk.is_empty() {
        cut_plate_holes(
            &format!("草图_补孔_{start}"),
            chunk,
            ts_hole_dia,
            x0 - 1.0,
            &plates,
        )?;
    }

    check_cancelled()?;
    control::progress(0.7, &format!("分步拉伸换热管：第 {start} 起共 {} 根", chunk.len()));
    let names: Vec<String> = (0..chunk.len())
        .map(|i| format!("{bundle_name}_换热管_{}", start + i))
        .collect();
    let r_to = tube_od_mm * 0.5;
    let r_ti = (r_to - tube_wall_mm).max(0.0);
    let created_tubes = extrude_tubes(
        &format!("草图_补管_{start}"),
        dxf_hollow_tubes(chunk, r_to, r_ti),
        x0,
        shell_len,
        &names,
    )?;

    if is_vertical {
        let mut to_vertical = plates;
        to_vertical.extend(created_tubes.iter().cloned());
        let refs: Vec<&str> = to_vertical.iter().map(String::as_str).collect();
        crate::core::cad_ops::rotate_vertical_bodies(&refs)?;
    }

    cmd(
        "material.assign",
        json!({ "bodies": created_tubes, "material": host_material }),
    )?;
    // 回到设计根，后续命令和用户操作不被留在管束组件内。
    cmd("component.activate", json!({ "component": 0 }))?;

    // 将新增换热管实体名去重追加回 attachment.params.sub_bodies 并刷新已渲染管数。
    let mut data_revision: Option<u64> = None;
    if let Ok(mut doc) = store::open(None) {
        if let Some(att) = doc
            .assembly_mut()
            .attachments
            .iter_mut()
            .find(|t| t.kind == "tube_bundle" && t.component.as_deref() == Some(bundle_name))
        {
            let mut sub: Vec<String> = att
                .params
                .get("sub_bodies")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            for tname in &created_tubes {
                if !sub.contains(tname) {
                    sub.push(tname.clone());
                }
            }
            let rendered_cnt = sub.iter().filter(|n| n.contains("_t_")).count();
            att.params.insert("sub_bodies".into(), json!(sub));
            att.params
                .insert("rendered_tube_count".into(), json!(rendered_cnt));
            data_revision = Some(store::save(&mut doc)?);
        }
    }

    let mut resp = json!({
        "ok": true,
        "kind": "tube_bundle",
        "stage": "tubes",
        "bundle_name": bundle_name,
        "added": created_tubes.len(),
        "next_start": start + created_tubes.len(),
        "total_tubes": total_tubes,
        "plate_count": bodies.iter().filter(|n| !n.contains("_rod_") && !n.contains("_sp_") && !n.contains("_t_")).count(),
        "skip_vertical_rotation": true,
    });
    if let Some(rev) = data_revision {
        resp["data_revision"] = json!(rev);
    }
    Ok(resp)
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

    #[test]
    fn default_max_rendered_tubes_is_full_zero() {
        assert_eq!(default_max_render(), 0);
        let input: TubeBundleInput = serde_json::from_value(json!({
            "parent_id": "shell_1"
        }))
        .expect("default TubeBundleInput should deserialize");
        assert_eq!(input.max_rendered_tubes, 0);
    }

    #[test]
    fn hollow_tubes_dxf_emits_concentric_outer_and_inner_circles() {
        let dxf = dxf_hollow_tubes(&[[0.0, 0.0], [32.0, 0.0]], 12.5, 10.0);
        assert_eq!(dxf.matches("CIRCLE").count(), 4);
        assert!(dxf.contains("12.5000"));
        assert!(dxf.contains("10.0000"));
    }

    #[test]
    fn gb151_tubesheet_projection_and_flanged_spec_match_standard() {
        assert_eq!(gb151_default_tube_projection_mm(19.0), 3.0);
        assert_eq!(gb151_default_tube_projection_mm(25.0), 3.0);
        assert_eq!(gb151_default_tube_projection_mm(32.0), 4.0);
        assert_eq!(gb151_default_tube_projection_mm(57.0), 5.0);
        let (od, bc, bh, bn) = flanged_tubesheet_spec(800.0, 12.0, 1.6);
        assert_eq!(od, 960.0);
        assert_eq!(bc, 915.0);
        assert_eq!(bh, 27.0);
        assert_eq!(bn, 24);
    }

    #[test]
    fn baffle_segment_and_tie_rod_assembly_mass_match_geometry() {
        // 25% 切口高度对应的弓形切除面积应约为 19.55%，而不是 25%
        let r = 298.0;
        let cap_ratio = circular_segment_area_mm2(r, r * 0.5) / (PI * r * r);
        assert!((cap_ratio - 0.1955).abs() < 0.001, "cap_ratio={cap_ratio}");

        // DN600, Φ25×2.5 中心距 32 双管程：验证精确折流板净面积与拉杆+空心定距管体积
        let centers = compute_tube_centers(287.5, 25.0, 32.0, 44.0, "triangular", 2);
        let hole_r = 25.25 * 0.5;
        let y_cut = safe_baffle_cut(&centers, r * 0.5, hole_r, r);
        let net_top = baffle_net_area_mm2(r, y_cut, &centers, hole_r, true);
        let net_bot = baffle_net_area_mm2(r, y_cut, &centers, hole_r, false);
        assert!((net_top - net_bot).abs() < 1e-6);
        assert!(net_top > 110_000.0 && net_top < 150_000.0, "net_top={net_top}");

        // Φ16 拉杆 + Φ24×3 空心定距管 + 2×M16 螺母，S30408 单套约 6.2 kg（远小于实心 Φ24 的 7.1 kg，且含定距管而非仅拉杆 3.14 kg）
        let vol = tie_rod_assembly_volume_mm3(16.0, 1952.0, 15.0, 9.0, 12.0, 1912.0);
        let kg = vol * 1e-9 * 7930.0;
        assert!(kg > 6.0 && kg < 6.4, "tie_rod_assy_kg={kg}");
    }
}
