//! 防腐内衬层建模（HG/T 20677-2013《橡胶衬里化工设备设计规范》、HG/T 20678-2023《衬里钢壳设计技术规定》、
//! GB/T 18241.1-2014《橡胶衬里 第1部分：设备防腐衬里》、HG/T 4088-2024《塑料衬里复合钢管和管件》）。
//!
//! 核心能力：
//! 1. 双层（底层软胶/过渡层 + 面层耐蚀硬/半硬胶）同心回转体实体建模，保证每层等厚无自交；
//! 2. 自动识别相邻左/右封头（平盖、椭圆、碟形、半球）并连续包覆内表面；
//! 3. 平盖-筒体 90° 内转角自动生成同心圆弧过渡倒角（默认 R10 mm，规范下限 R5 mm）；
//! 4. 自动识别挂载在筒节及已包覆封头上的管口与人孔，生成接管内壁 + 根部圆弧过渡 + 法兰密封面翻边
//!    （外径严格避让螺栓孔）及人孔盖内衬圆盘；
//! 5. 精确统计筒体 + 封头 + 管口/翻边总衬里面积与质量，兼顾 SolidCraft 256 `host_calls` 上限。

use crate::catalog;
use crate::core::cad_ops::{
    append_sub_bodies, create_component, hex_nut_dims_mm, join_hex_nut, orient_body_from_x,
    ortho_basis,
};
use crate::core::pipeline::radial_dir;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::parent_resolve::{head_outer_surface_x, resolve_parent, ResolvedParent};
use crate::schema::{Document, MainComponent};
use crate::standards::data::materials_data::{self, LiningSpec};
use crate::store::cmd;
use crate::topology::{self, Slot};
use serde_json::{json, Map, Value};
use std::f64::consts::{FRAC_PI_2, PI};

/// 衬里建模输入参数（由 `builders/internal.rs` 透传）。
#[derive(Debug, Clone)]
pub(crate) struct LiningBuildConfig {
    pub id: String,
    #[allow(dead_code)]
    pub parent_id: String,
    pub x_abs: f64,
    pub angle_deg: f64,
    pub raw_lining_material: String,
    pub thickness_mm: Option<f64>,
    pub lining_length_mm: Option<f64>,
    pub with_vent_hole: Option<bool>,
    pub lining_layers: Option<u32>,
    pub base_layer_thickness_mm: Option<f64>,
    pub corner_fillet_r_mm: Option<f64>,
    pub nozzle_fillet_r_mm: Option<f64>,
    pub cover_heads: Option<bool>,
    pub cover_nozzles: Option<bool>,
    pub preview: bool,
}

/// 衬里建模输出。
#[derive(Debug, Clone)]
pub(crate) struct LiningBuildOutput {
    pub component_name: String,
    pub primary_body: String,
    pub all_bodies: Vec<String>,
    pub spec_str: String,
}

/// 判断衬里代码是否属于橡胶衬里（适用 HG/T 20677-2013 / HG/T 20678-2023 / GB/T 18241.1-2014）。
pub(crate) fn is_rubber_lining(code: &str) -> bool {
    let u = code.trim().to_ascii_uppercase();
    matches!(
        u.as_str(),
        "NR" | "IIR" | "CR" | "EPDM" | "RUBBER" | "RUBBER_LINED"
    ) || u.contains("RUBBER")
        || u.contains("IIR")
        || u.contains("EPDM")
}

/// 相邻封头几何描述。
#[derive(Debug, Clone)]
pub(crate) struct AdjacentHead {
    pub id: String,
    pub kind: String,
    pub di_mm: f64,
    #[allow(dead_code)]
    pub thickness_mm: f64,
    pub straight_flange_mm: f64,
    pub crown_radius_mm: f64,
    pub knuckle_radius_mm: f64,
    #[allow(dead_code)]
    pub slot: Slot,
}

fn push_unique_pt(pts: &mut Vec<[f64; 2]>, x: f64, y: f64) {
    let y_clamped = y.max(0.0);
    if let Some(last) = pts.last() {
        if (last[0] - x).abs() + (last[1] - y_clamped).abs() < 1e-4 {
            return;
        }
    }
    pts.push([x, y_clamped]);
}

/// 沿封头/筒体连续内表面生成单侧边界点列（自左端向右侧推进），
/// `offset` 为相对钢壳内壁向介质侧（容器内部）的法向偏移量（mm）。
fn sample_vessel_surface(
    x_shell_start: f64,
    x_shell_end: f64,
    r_shell: f64,
    left_head: Option<&AdjacentHead>,
    right_head: Option<&AdjacentHead>,
    corner_fillet_r: f64,
    offset: f64,
) -> Vec<[f64; 2]> {
    let mut pts: Vec<[f64; 2]> = Vec::with_capacity(64);
    let r_cyl = (r_shell - offset).max(10.0);
    let arc_segs = 8usize;
    let head_segs = 14usize;

    // 1. 左端封头（若存在）
    if let Some(lh) = left_head {
        match lh.kind.as_str() {
            "flat_head" => {
                // 平盖内表面在 x_shell_start；圆弧圆心 (x_shell_start + R, r_shell - R)
                let r_f = corner_fillet_r.min(r_shell * 0.25).min((x_shell_end - x_shell_start) * 0.25);
                let r_arc = (r_f - offset).max(0.5);
                let cx = x_shell_start + r_f;
                let cy = r_shell - r_f;
                push_unique_pt(&mut pts, x_shell_start + offset, 0.0);
                push_unique_pt(&mut pts, x_shell_start + offset, cy.max(0.0));
                // 从 π（贴左平盖）顺时针扫到 π/2（贴筒体内壁）
                for i in 0..=arc_segs {
                    let th = PI - FRAC_PI_2 * (i as f64 / arc_segs as f64);
                    push_unique_pt(&mut pts, cx + r_arc * th.cos(), cy + r_arc * th.sin());
                }
            }
            "elliptical_head" => {
                let h2 = lh.straight_flange_mm.max(0.0);
                let x_tan = x_shell_start - h2;
                let a = (r_shell - offset).max(10.0);
                let b = (r_shell * 0.5 - offset).max(5.0);
                // 顶点 (-b, 0) 到切线 (0, a)
                for i in 0..=head_segs {
                    let th = PI - FRAC_PI_2 * (i as f64 / head_segs as f64);
                    push_unique_pt(&mut pts, x_tan + b * th.cos(), a * th.sin());
                }
                push_unique_pt(&mut pts, x_shell_start, r_cyl);
            }
            "spherical_head" => {
                let h2 = lh.straight_flange_mm.max(0.0);
                let x_tan = x_shell_start - h2;
                let r_s = (r_shell - offset).max(10.0);
                for i in 0..=head_segs {
                    let th = PI - FRAC_PI_2 * (i as f64 / head_segs as f64);
                    push_unique_pt(&mut pts, x_tan + r_s * th.cos(), r_s * th.sin());
                }
                push_unique_pt(&mut pts, x_shell_start, r_cyl);
            }
            "dished_head" => {
                let h2 = lh.straight_flange_mm.max(0.0);
                let x_tan = x_shell_start - h2;
                let ri = lh.crown_radius_mm.max(lh.di_mm * 0.6);
                let r_k = lh.knuckle_radius_mm.max(lh.di_mm * 0.06).min(ri - 10.0);
                let cos_t = ((r_shell - r_k) / (ri - r_k)).clamp(-1.0, 1.0);
                let theta = cos_t.acos(); // 球冠与转角切点角（自 +Y 起）
                let hi = ri - (ri - r_k) * theta.sin();
                let xc_s = x_tan - (hi - ri);
                let r_crown = (ri - offset).max(10.0);
                let r_kn = (r_k - offset).max(0.5);
                let yc_k = if offset < r_k {
                    r_shell - r_k
                } else {
                    (r_cyl - r_kn).max(0.0)
                };
                // 球冠段：从顶点 (-X 方向，角 π) 到切点 (π - (π/2 - theta) = π/2 + theta)
                let crown_segs = 8usize;
                for i in 0..=crown_segs {
                    let alpha = (FRAC_PI_2 - theta) * (i as f64 / crown_segs as f64);
                    let x = xc_s - r_crown * alpha.cos();
                    let y = r_crown * alpha.sin();
                    push_unique_pt(&mut pts, x, y);
                }
                // 转角段：圆心 (x_tan, yc_k)，角从 (π/2 + theta) 到 π/2
                let kn_segs = 6usize;
                for i in 1..=kn_segs {
                    let phi = FRAC_PI_2 + theta * (1.0 - i as f64 / kn_segs as f64);
                    let x = x_tan + r_kn * phi.cos();
                    let y = yc_k + r_kn * phi.sin();
                    push_unique_pt(&mut pts, x, y);
                }
                push_unique_pt(&mut pts, x_shell_start, r_cyl);
            }
            _ => {
                push_unique_pt(&mut pts, x_shell_start, r_cyl);
            }
        }
    } else {
        push_unique_pt(&mut pts, x_shell_start, r_cyl);
    }

    // 2. 右端封头（若存在）
    if let Some(rh) = right_head {
        match rh.kind.as_str() {
            "flat_head" => {
                let r_f = corner_fillet_r.min(r_shell * 0.25).min((x_shell_end - x_shell_start) * 0.25);
                let r_arc = (r_f - offset).max(0.5);
                let cx = x_shell_end - r_f;
                let cy = r_shell - r_f;
                // 从 π/2（贴筒体内壁）顺时针扫到 0（贴右平盖）
                for i in 0..=arc_segs {
                    let th = FRAC_PI_2 * (1.0 - i as f64 / arc_segs as f64);
                    push_unique_pt(&mut pts, cx + r_arc * th.cos(), cy + r_arc * th.sin());
                }
                push_unique_pt(&mut pts, x_shell_end - offset, 0.0);
            }
            "elliptical_head" => {
                let h2 = rh.straight_flange_mm.max(0.0);
                let x_tan = x_shell_end + h2;
                let a = (r_shell - offset).max(10.0);
                let b = (r_shell * 0.5 - offset).max(5.0);
                push_unique_pt(&mut pts, x_shell_end, r_cyl);
                for i in 0..=head_segs {
                    let th = FRAC_PI_2 * (1.0 - i as f64 / head_segs as f64);
                    push_unique_pt(&mut pts, x_tan + b * th.cos(), a * th.sin());
                }
            }
            "spherical_head" => {
                let h2 = rh.straight_flange_mm.max(0.0);
                let x_tan = x_shell_end + h2;
                let r_s = (r_shell - offset).max(10.0);
                push_unique_pt(&mut pts, x_shell_end, r_cyl);
                for i in 0..=head_segs {
                    let th = FRAC_PI_2 * (1.0 - i as f64 / head_segs as f64);
                    push_unique_pt(&mut pts, x_tan + r_s * th.cos(), r_s * th.sin());
                }
            }
            "dished_head" => {
                let h2 = rh.straight_flange_mm.max(0.0);
                let x_tan = x_shell_end + h2;
                let ri = rh.crown_radius_mm.max(rh.di_mm * 0.6);
                let r_k = rh.knuckle_radius_mm.max(rh.di_mm * 0.06).min(ri - 10.0);
                let cos_t = ((r_shell - r_k) / (ri - r_k)).clamp(-1.0, 1.0);
                let theta = cos_t.acos();
                let hi = ri - (ri - r_k) * theta.sin();
                let xc_s = x_tan + hi - ri;
                let r_crown = (ri - offset).max(10.0);
                let r_kn = (r_k - offset).max(0.5);
                let yc_k = if offset < r_k {
                    r_shell - r_k
                } else {
                    (r_cyl - r_kn).max(0.0)
                };
                push_unique_pt(&mut pts, x_shell_end, r_cyl);
                let kn_segs = 6usize;
                for i in 0..=kn_segs {
                    let phi = FRAC_PI_2 - theta * (i as f64 / kn_segs as f64);
                    let x = x_tan + r_kn * phi.cos();
                    let y = yc_k + r_kn * phi.sin();
                    push_unique_pt(&mut pts, x, y);
                }
                let crown_segs = 8usize;
                for i in 1..=crown_segs {
                    let alpha = (FRAC_PI_2 - theta) * (1.0 - i as f64 / crown_segs as f64);
                    let x = xc_s + r_crown * alpha.cos();
                    let y = r_crown * alpha.sin();
                    push_unique_pt(&mut pts, x, y);
                }
            }
            _ => {
                push_unique_pt(&mut pts, x_shell_end, r_cyl);
            }
        }
    } else {
        push_unique_pt(&mut pts, x_shell_end, r_cyl);
    }

    pts
}

/// 生成单层容器主体（筒体 + 可选左/右封头 + 平盖内转角圆弧）的 `XY` 闭合回转截面轮廓。
/// `off_out` 为该层外表面（贴钢壳侧）距钢壳内壁的距离，`off_in` 为内表面（贴介质侧）距钢壳内壁的距离。
#[allow(clippy::too_many_arguments)]
pub(crate) fn vessel_lining_layer_profile_xy(
    x_shell_start: f64,
    x_shell_end: f64,
    r_shell: f64,
    left_head: Option<&AdjacentHead>,
    right_head: Option<&AdjacentHead>,
    corner_fillet_r: f64,
    off_out: f64,
    off_in: f64,
) -> Vec<[f64; 2]> {
    let outer = sample_vessel_surface(
        x_shell_start,
        x_shell_end,
        r_shell,
        left_head,
        right_head,
        corner_fillet_r,
        off_out,
    );
    let inner = sample_vessel_surface(
        x_shell_start,
        x_shell_end,
        r_shell,
        left_head,
        right_head,
        corner_fillet_r,
        off_in,
    );
    let mut poly = Vec::with_capacity(outer.len() + inner.len());
    for p in outer {
        push_unique_pt(&mut poly, p[0], p[1]);
    }
    for p in inner.into_iter().rev() {
        push_unique_pt(&mut poly, p[0], p[1]);
    }
    poly
}

/// 由轴对称母线点列（`[x, r]`）按 Pappus 圆台求和公式计算精确回转表面积（m²）。
pub(crate) fn revolved_surface_area_m2(pts: &[[f64; 2]]) -> f64 {
    let mut area_mm2 = 0.0;
    for w in pts.windows(2) {
        let dx = w[1][0] - w[0][0];
        let dy = w[1][1] - w[0][1];
        let ds = dx.hypot(dy);
        let r_mid = 0.5 * (w[0][1] + w[1][1]);
        area_mm2 += 2.0 * PI * r_mid * ds;
    }
    area_mm2 * 1e-6
}

/// 沿接管本地 `+X` 轴生成单侧边界点列（自容器内壁根部圆弧 → 接管内孔 → 法兰密封面翻边圆弧 → 翻边外缘）：
/// - `x = 0` 为容器内壁基准面，`x = bore_len` 为法兰密封面基准面；
/// - `offset` 为相对钢壁向介质侧的法向偏移量（底层 `[0, base_thk]`，面层 `[base_thk, total_thk]`）。
fn sample_nozzle_surface(
    r_bore: f64,
    bore_len: f64,
    r_turnover: f64,
    r_root: f64,
    r_face: f64,
    offset: f64,
) -> Vec<[f64; 2]> {
    let mut pts: Vec<[f64; 2]> = Vec::with_capacity(24);
    let segs = 6usize;

    // 1. 根部过渡圆弧（容器内壁 x=-offset 过渡到接管内壁 y=r_bore-offset）
    // 圆心 (r_root, r_bore + r_root)，半径 r_root + offset，角度 π → 3π/2
    let cx_root = r_root;
    let cy_root = r_bore + r_root;
    let r_root_off = r_root + offset;
    for i in 0..=segs {
        let th = PI + FRAC_PI_2 * (i as f64 / segs as f64);
        push_unique_pt(&mut pts, cx_root + r_root_off * th.cos(), cy_root + r_root_off * th.sin());
    }

    // 2. 法兰端面翻边圆弧（接管内壁 y=r_bore-offset 过渡到法兰密封面 x=bore_len+offset）
    // 圆心 (bore_len - r_face, r_bore + r_face)，半径 r_face + offset，角度 -π/2 → 0
    let cx_face = bore_len - r_face;
    let cy_face = r_bore + r_face;
    let r_face_off = r_face + offset;
    for i in 0..=segs {
        let th = -FRAC_PI_2 + FRAC_PI_2 * (i as f64 / segs as f64);
        push_unique_pt(&mut pts, cx_face + r_face_off * th.cos(), cy_face + r_face_off * th.sin());
    }

    // 3. 法兰密封面翻边外缘（严格避让螺栓孔）
    let r_end = r_turnover.max(r_bore + r_face + 2.0);
    push_unique_pt(&mut pts, bore_len + offset, r_end);
    pts
}

/// 生成单层接管/人孔内壁 + 根部圆弧 + 法兰密封面翻边的 `XY` 闭合回转轮廓（本地 `+X` 轴为接管外伸方向）。
pub(crate) fn nozzle_lining_layer_profile_xy(
    r_bore: f64,
    bore_len: f64,
    r_turnover: f64,
    nozzle_fillet_r: f64,
    off_out: f64,
    off_in: f64,
) -> Vec<[f64; 2]> {
    let r_max_fillet = (bore_len * 0.35)
        .min((r_turnover - r_bore).max(2.0) * 0.85)
        .max(2.0);
    let r_root = nozzle_fillet_r.min(r_max_fillet).max(2.0);
    let r_face = nozzle_fillet_r.min(r_max_fillet).max(2.0);
    let outer = sample_nozzle_surface(r_bore, bore_len, r_turnover, r_root, r_face, off_out);
    let inner = sample_nozzle_surface(r_bore, bore_len, r_turnover, r_root, r_face, off_in);
    let mut poly = Vec::with_capacity(outer.len() + inner.len());
    for p in outer {
        push_unique_pt(&mut poly, p[0], p[1]);
    }
    for p in inner.into_iter().rev() {
        push_unique_pt(&mut poly, p[0], p[1]);
    }
    poly
}

/// 生成单层人孔盖内衬圆盘的 `XY` 闭合回转轮廓（紧贴人孔盖内密封面，位于 `x = bore_len + total_thk` 外侧或内侧贴合）。
pub(crate) fn manhole_cover_lining_profile_xy(
    x_cover_inner: f64,
    r_turnover: f64,
    off_out: f64,
    off_in: f64,
) -> Vec<[f64; 2]> {
    let x_out = x_cover_inner - off_out;
    let x_in = x_cover_inner - off_in;
    vec![
        [x_in, 0.0],
        [x_out, 0.0],
        [x_out, r_turnover],
        [x_in, r_turnover],
    ]
}

fn build_adjacent_head(comp: &MainComponent, slot: &Slot) -> Option<AdjacentHead> {
    if !matches!(
        comp.kind.as_str(),
        "flat_head" | "elliptical_head" | "dished_head" | "spherical_head"
    ) {
        return None;
    }
    let d = comp.params.get("diameter_mm").and_then(|v| v.as_f64())?;
    let t = comp
        .params
        .get("nominal_thickness_mm")
        .or_else(|| comp.params.get("thickness_mm"))
        .and_then(|v| v.as_f64())
        .unwrap_or(10.0);
    let basis = comp
        .params
        .get("diameter_basis")
        .and_then(|v| v.as_str())
        .unwrap_or("ID");
    let di = if basis.eq_ignore_ascii_case("OD") {
        d - 2.0 * t
    } else {
        d
    };
    let h2 = comp
        .params
        .get("straight_flange_mm")
        .and_then(|v| v.as_f64())
        .unwrap_or(match comp.kind.as_str() {
            "elliptical_head" => 40.0,
            "dished_head" | "spherical_head" => 25.0,
            _ => 0.0,
        });
    let crown_r = comp
        .params
        .get("crown_radius_mm")
        .and_then(|v| v.as_f64())
        .unwrap_or(di);
    let knuckle_r = comp
        .params
        .get("knuckle_radius_mm")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.10 * di);
    Some(AdjacentHead {
        id: comp.id.clone(),
        kind: comp.kind.clone(),
        di_mm: di,
        thickness_mm: t,
        straight_flange_mm: h2,
        crown_radius_mm: crown_r,
        knuckle_radius_mm: knuckle_r,
        slot: slot.clone(),
    })
}

fn find_adjacent_heads(
    doc: &Document,
    parent: &ResolvedParent,
    slots: &[Slot],
) -> (Option<AdjacentHead>, Option<AdjacentHead>) {
    let Some(assembly) = doc.assembly() else {
        return (None, None);
    };
    let mut left_head = None;
    let mut right_head = None;
    for c in &assembly.main_components {
        if c.id == parent.id {
            continue;
        }
        let Some(sl) = slots.iter().find(|s| s.id == c.id) else {
            continue;
        };
        if (sl.end_mm() - parent.slot.start_mm).abs() <= 2.0 && left_head.is_none() {
            left_head = build_adjacent_head(c, sl);
        } else if (sl.start_mm - parent.slot.end_mm()).abs() <= 2.0 && right_head.is_none() {
            right_head = build_adjacent_head(c, sl);
        }
    }
    (left_head, right_head)
}

/// 识别并计算每个待衬管口/人孔的 3D 定位与翻边尺寸。
struct NozzleLiningTarget {
    tag: String,
    origin: [f64; 3],
    axis: [f64; 3],
    r_bore: f64,
    bore_len: f64,
    r_turnover: f64,
    is_manhole: bool,
    cover_gap_mm: f64,
}

fn collect_nozzle_targets(
    doc: &Document,
    parent: &ResolvedParent,
    slots: &[Slot],
    left_head: Option<&AdjacentHead>,
    right_head: Option<&AdjacentHead>,
) -> Vec<NozzleLiningTarget> {
    let Some(assembly) = doc.assembly() else {
        return Vec::new();
    };
    let mut valid_parents: Vec<&str> = vec![parent.id.as_str()];
    if let Some(lh) = left_head {
        valid_parents.push(lh.id.as_str());
    }
    if let Some(rh) = right_head {
        valid_parents.push(rh.id.as_str());
    }

    let mut targets = Vec::new();
    for att in &assembly.attachments {
        if att.kind != "nozzle_manhole" {
            continue;
        }
        let Some(pid) = att.parent_id.as_deref() else {
            continue;
        };
        if !valid_parents.contains(&pid) {
            continue;
        }
        let tag = att
            .params
            .get("tag")
            .and_then(|v| v.as_str())
            .unwrap_or(&att.id)
            .to_string();
        let dn = att.params.get("dn").and_then(|v| v.as_f64()).unwrap_or(0.0);
        if dn <= 0.0 {
            continue;
        }
        let pipe_od = att
            .params
            .get("pipe_od_mm")
            .and_then(|v| v.as_f64())
            .unwrap_or(dn);
        let pipe_wall = att
            .params
            .get("pipe_thickness_mm")
            .or_else(|| att.params.get("neck_s_mm"))
            .and_then(|v| v.as_f64())
            .unwrap_or(6.0);
        let r_bore = ((pipe_od - 2.0 * pipe_wall) * 0.5).max(8.0);
        let is_manhole = att
            .params
            .get("is_manhole")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
            || att
                .params
                .get("cover_thickness_mm")
                .and_then(|v| v.as_f64())
                .map(|t| t > 0.0)
                .unwrap_or(false);

        let flg_std = att
            .params
            .get("flange_standard")
            .or_else(|| att.params.get("standard"))
            .and_then(|v| v.as_str())
            .unwrap_or("HG/T 20592-2009");
        let rating = att
            .params
            .get("pressure_rating")
            .and_then(|v| v.as_str())
            .unwrap_or("PN16");

        // 计算法兰密封面翻边外径（严格避让螺栓孔边缘至少 3 mm）
        let r_turnover = if is_manhole {
            let md = catalog::manhole_dims(flg_std, dn, rating);
            let bc = att
                .params
                .get("bolt_circle_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(md.bolt_circle_mm);
            let bd = att
                .params
                .get("bolt_dia_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(md.bolt_dia_mm);
            let rf_od = att
                .params
                .get("rf_od_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or((bc - bd - 10.0).max(pipe_od + 30.0));
            let r_clear = if bc > 1.0 {
                bc * 0.5 - (bd + 2.0) * 0.5 - 3.0
            } else {
                rf_od * 0.5
            };
            (rf_od * 0.5).min(r_clear).max(r_bore + 12.0)
        } else {
            let fdims = catalog::flange_dims(flg_std, rating, dn, pipe_od);
            let bc = att
                .params
                .get("bolt_circle_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(fdims.bolt_circle_mm);
            let bh = att
                .params
                .get("bolt_hole_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(fdims.bolt_hole_mm);
            let rf_od = att
                .params
                .get("rf_od_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(fdims.rf_od_mm);
            let r_clear = if bc > 1.0 {
                bc * 0.5 - bh * 0.5 - 3.0
            } else {
                rf_od * 0.5
            };
            (rf_od * 0.5).min(r_clear).max(r_bore + 8.0)
        };

        let proj = att
            .params
            .get("projection_mm")
            .and_then(|v| v.as_f64())
            .unwrap_or(200.0);
        let angle_deg = att
            .params
            .get("angle_deg")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);

        // 根据父构件类型求取容器内壁起始点与外伸轴向
        let (origin, axis, bore_len) = if pid == parent.id {
            let x_ax = att
                .params
                .get("abs_x_mm")
                .and_then(|v| v.as_f64())
                .or_else(|| topology::attachment_x(att, slots))
                .unwrap_or(parent.slot.start_mm + parent.slot.length_mm * 0.5);
            let d = radial_dir(angle_deg);
            let r_in = parent.di_mm * 0.5;
            let orig = [x_ax, d[1] * r_in, d[2] * r_in];
            let len = if is_manhole {
                let h1 = att
                    .params
                    .get("h1_mm")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(proj);
                (parent.thickness_mm + h1).max(40.0)
            } else {
                (parent.thickness_mm + proj).max(40.0)
            };
            (orig, d, len)
        } else {
            let Ok((hp, _)) = resolve_parent(doc, pid, &["flat_head", "elliptical_head", "dished_head", "spherical_head"], "") else {
                continue;
            };
            let sign = if hp.direction.eq_ignore_ascii_case("-X") {
                -1.0
            } else {
                1.0
            };
            let rad_off = att
                .params
                .get("radial_offset_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0)
                .abs();
            let d = radial_dir(angle_deg);
            let x_outer = head_outer_surface_x(&hp, rad_off);
            let x_inner = x_outer - sign * hp.thickness_mm;
            let orig = [x_inner, d[1] * rad_off, d[2] * rad_off];
            let len = if is_manhole {
                let h1 = att
                    .params
                    .get("h1_mm")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(proj);
                (hp.thickness_mm + h1).max(40.0)
            } else {
                (hp.thickness_mm + proj).max(40.0)
            };
            (orig, [sign, 0.0, 0.0], len)
        };

        targets.push(NozzleLiningTarget {
            tag,
            origin,
            axis,
            r_bore,
            bore_len,
            r_turnover,
            is_manhole,
            cover_gap_mm: 3.0, // 法兰垫片压紧间隙
        });
    }
    targets
}

/// 旋转生成单张 `XY` 平面轮廓的 360° 回转实体（绕世界 X 轴）。
fn revolve_xy_profile(
    sketch_name: &str,
    body_name: &str,
    pts: &[[f64; 2]],
) -> Result<(), PluginError> {
    cmd("sketch.create", json!({ "plane": "XY", "name": sketch_name }))?;
    cmd("sketch.line", json!({ "points": pts, "closed": true }))?;
    cmd(
        "solid.revolve",
        json!({
            "sketch": sketch_name,
            "axis": { "type": "world", "axis": "X" },
            "angle": 360.0,
            "profiles": "all",
            "operation": "new",
            "body_name": body_name,
        }),
    )?;
    Ok(())
}

/// 按 GB/T 18241.1-2014 / HG/T 20677-2013 常规压延胶板规格（2 mm / 3 mm），
/// 为双层衬胶推算默认底层厚度（如 5 mm → 3+2 mm，4 mm → 2+2 mm，6 mm → 3+3 mm）。
pub(crate) fn default_double_layer_base_mm(total_thk_mm: f64, is_rubber: bool) -> f64 {
    if is_rubber {
        if (total_thk_mm - 5.0).abs() <= 0.25 {
            return 3.0;
        }
        if (total_thk_mm - 7.0).abs() <= 0.25 {
            return 4.0;
        }
    }
    total_thk_mm * 0.5
}

/// 执行完整的防腐衬里 3D 实体构建（兼容单层塑料/砖板及 HG/T 20677-2013 双层全包覆衬胶）。
pub(crate) fn build_lining(
    doc: &Document,
    parent: &ResolvedParent,
    slots: &[Slot],
    cfg: &LiningBuildConfig,
    params: &mut Map<String, Value>,
) -> Result<LiningBuildOutput, PluginError> {
    let lspec: &'static LiningSpec = materials_data::lookup_lining(&cfg.raw_lining_material)
        .or_else(|| materials_data::lining_spec(&cfg.raw_lining_material))
        .ok_or_else(|| {
            invalid(
                "lining_material",
                format!(
                    "未识别的衬里材料 {}；支持 PTFE/PFA/FEP/PO/UHMWPE/PP/NR/IIR/CR/EPDM/GLASS_FLAKE/GLASS/BRICK/GRAPHITE/AL2O3",
                    cfg.raw_lining_material
                ),
            )
        })?;

    let is_rubber = is_rubber_lining(lspec.code);
    let lin_thk = cfg
        .thickness_mm
        .unwrap_or(lspec.default_thickness_mm)
        .clamp(1.0, 100.0);
    let layers: u32 = cfg
        .lining_layers
        .unwrap_or(if is_rubber { 2 } else { 1 })
        .clamp(1, 2);
    let base_thk = if layers >= 2 {
        cfg.base_layer_thickness_mm
            .unwrap_or_else(|| default_double_layer_base_mm(lin_thk, is_rubber))
            .clamp(0.5, (lin_thk - 0.5).max(0.5))
    } else {
        lin_thk
    };
    let top_thk = (lin_thk - base_thk).max(0.0);

    let corner_fillet_r = cfg
        .corner_fillet_r_mm
        .unwrap_or(if is_rubber { 10.0 } else { 5.0 })
        .clamp(2.0, 50.0);
    let nozzle_fillet_r = cfg
        .nozzle_fillet_r_mm
        .unwrap_or(if is_rubber { 6.0 } else { 4.0 })
        .clamp(2.0, 30.0);

    let cover_heads = cfg.cover_heads.unwrap_or(is_rubber);
    let cover_nozzles = cfg.cover_nozzles.unwrap_or(is_rubber);

    let di = parent.di_mm;
    let r_shell = di * 0.5;
    let t_shell = parent.thickness_mm;

    let lin_len = cfg
        .lining_length_mm
        .unwrap_or(parent.slot.length_mm)
        .clamp(50.0, parent.slot.length_mm);
    let full_shell = (lin_len - parent.slot.length_mm).abs() <= 2.0;
    let x_start = if full_shell {
        parent.slot.start_mm
    } else {
        (cfg.x_abs - lin_len * 0.5).max(parent.slot.start_mm)
    };
    let x_end = (x_start + lin_len).min(parent.slot.end_mm());

    let with_vent = cfg.with_vent_hole.unwrap_or(lspec.vent_hole_allowed);
    let boss_spec = materials_data::find_vent_hole_boss(lspec.code);
    if with_vent && !lspec.vent_hole_allowed {
        return Err(invalid(
            "with_vent_hole",
            format!(
                "{}（{}）严禁在壳体开设通气检漏孔（工艺红线）",
                lspec.name_cn, lspec.code
            ),
        ));
    }

    let (left_head, right_head) = if cover_heads && full_shell {
        find_adjacent_heads(doc, parent, slots)
    } else {
        (None, None)
    };

    let nozzle_targets = if cover_nozzles {
        collect_nozzle_targets(
            doc,
            parent,
            slots,
            left_head.as_ref(),
            right_head.as_ref(),
        )
    } else {
        Vec::new()
    };

    control::progress(
        0.25,
        &format!(
            "创建防腐内衬 {}：{} {}层 δ{lin_thk:.1}",
            cfg.id, lspec.code, layers
        ),
    );

    let (cid, cname, bname) = create_component(&format!("LINING_{}_DN{di:.0}", lspec.code))?;
    let mut sub_bodies: Vec<String> = Vec::new();
    let mut all_bodies: Vec<String> = vec![bname.clone()];

    // 分层偏移区间：单层 [(0, lin_thk)]，双层 [(0, base_thk), (base_thk, lin_thk)]
    let layer_ranges: Vec<(f64, f64, &str)> = if layers >= 2 && top_thk >= 0.2 {
        vec![(0.0, base_thk, "底层"), (base_thk, lin_thk, "面层")]
    } else {
        vec![(0.0, lin_thk, "底层")]
    };

    // 1. 生成主体（筒节 + 封头 + 内转角圆弧）各层回转体；实时预览仅绘单层总包络以保证 300 ms 流畅度
    let render_layers: Vec<(f64, f64, &str)> = if cfg.preview {
        vec![(0.0, lin_thk, "底层")]
    } else {
        layer_ranges.clone()
    };
    for (li, &(off_out, off_in, suffix)) in render_layers.iter().enumerate() {
        let body_i = if li == 0 {
            bname.clone()
        } else {
            let nb = format!("{bname}_{suffix}");
            sub_bodies.push(nb.clone());
            all_bodies.push(nb.clone());
            nb
        };
        let sk_i = format!("草图_衬里_{suffix}_{cid}");
        let prof = vessel_lining_layer_profile_xy(
            x_start,
            x_end,
            r_shell,
            left_head.as_ref(),
            right_head.as_ref(),
            corner_fillet_r,
            off_out,
            off_in,
        );
        revolve_xy_profile(&sk_i, &body_i, &prof)?;
    }

    // 2. 生成管口/人孔内壁 + 根部圆弧 + 法兰密封面翻边（+ 人孔盖内衬盘）；
    //    insert-internal / job 入口放宽至 64 处管口，非 job 级联入口保守限制 10 处防撞穿 256 host_calls 上限。
    let max_modeled_nozzles = if crate::store::is_job_budget() {
        64usize
    } else {
        10usize
    };
    let mut modeled_nozzle_count = 0usize;
    if !cfg.preview && !nozzle_targets.is_empty() {
        for (ni, nt) in nozzle_targets.iter().take(max_modeled_nozzles).enumerate() {
            for (li, &(off_out, off_in, suffix)) in layer_ranges.iter().enumerate() {
                let nb = format!("{bname}_接管衬里{ni}_{suffix}");
                let sk = format!("草图_衬里接管_{ni}_{li}_{cid}");
                let prof = nozzle_lining_layer_profile_xy(
                    nt.r_bore,
                    nt.bore_len,
                    nt.r_turnover,
                    nozzle_fillet_r,
                    off_out,
                    off_in,
                );
                revolve_xy_profile(&sk, &nb, &prof)?;
                orient_body_from_x(&nb, nt.origin, nt.axis)?;
                sub_bodies.push(nb.clone());
                all_bodies.push(nb);

                // 人孔盖内衬圆盘（贴合人孔盖内密封面）
                if nt.is_manhole {
                    let cb = format!("{bname}_人孔盖衬里{ni}_{suffix}");
                    let sk_c = format!("草图_衬里人孔盖_{ni}_{li}_{cid}");
                    let x_cover_inner = nt.bore_len + lin_thk + nt.cover_gap_mm + lin_thk;
                    let cprof = manhole_cover_lining_profile_xy(
                        x_cover_inner,
                        nt.r_turnover,
                        off_out,
                        off_in,
                    );
                    revolve_xy_profile(&sk_c, &cb, &cprof)?;
                    orient_body_from_x(&cb, nt.origin, nt.axis)?;
                    sub_bodies.push(cb.clone());
                    all_bodies.push(cb);
                }
            }
            modeled_nozzle_count += 1;
        }
    }

    // 3. 可选壳体通气检漏短管 + 正六角 M10 检漏丝堵（HG/T 4088-2024）
    if !cfg.preview && with_vent {
        let vd = radial_dir(cfg.angle_deg);
        let r_lin_out = di * 0.5;
        let boss_b = format!("{bname}_通气检漏短管");
        let (boss_od, boss_wall, boss_h, has_plug): (f64, f64, f64, bool) = match lspec.code {
            "PTFE" | "PFA" | "FEP" | "ETFE" | "PVDF" | "ECTFE" => (18.0, 4.0, 35.0, true),
            "PO" | "HDPE" | "UHMWPE" | "PP" | "PVC" | "CPVC" => (14.0, 3.0, 25.0, false),
            _ => (16.0, 3.5, 30.0, false),
        };
        let boss_r = boss_od * 0.5;
        let hole_r = boss_spec
            .map(|bs| (bs.hole_dia_mm * 0.5).max(2.0))
            .unwrap_or((boss_r - boss_wall).max(2.5));
        let vent_x = x_start + (x_end - x_start) * 0.5;
        cmd(
            "solid.cylinder",
            json!({
                "radius": boss_r,
                "height": t_shell + boss_h + 1.0,
                "base": [vent_x, vd[1] * (r_lin_out - 1.0), vd[2] * (r_lin_out - 1.0)],
                "axis": vd,
                "operation": "new",
                "body_name": boss_b,
            }),
        )?;
        cmd(
            "solid.cylinder",
            json!({
                "radius": hole_r,
                "height": t_shell + boss_h + 10.0,
                "base": [vent_x, vd[1] * (r_lin_out - 4.0), vd[2] * (r_lin_out - 4.0)],
                "axis": vd,
                "operation": "cut",
                "targets": [boss_b],
            }),
        )?;
        if has_plug {
            let (plug_s, plug_h) = hex_nut_dims_mm(10.0);
            let (vu, vv) = ortho_basis(vd);
            let r_tip = r_lin_out + t_shell + boss_h;
            join_hex_nut(
                &format!("草图_检漏孔堵头_{cid}"),
                [vent_x, vd[1] * r_tip, vd[2] * r_tip],
                vd,
                vu,
                vv,
                plug_s,
                plug_h,
                &boss_b,
            )?;
        }
        sub_bodies.push(boss_b.clone());
        all_bodies.push(boss_b);
    }

    append_sub_bodies(params, sub_bodies);

    // 4. 精确面积与质量计算（全部筒体 + 封头 + 全部管口/翻边/人孔盖，不受建模数量截断影响）
    let vessel_outer_pts = sample_vessel_surface(
        x_start,
        x_end,
        r_shell,
        left_head.as_ref(),
        right_head.as_ref(),
        corner_fillet_r,
        0.0,
    );
    let vessel_area_m2 = revolved_surface_area_m2(&vessel_outer_pts);
    let shell_only_area_m2 = PI * di * (x_end - x_start) * 1e-6;
    let heads_area_m2 = (vessel_area_m2 - shell_only_area_m2).max(0.0);

    let mut nozzles_area_m2 = 0.0;
    let mut covered_nozzle_tags: Vec<String> = Vec::new();
    for nt in &nozzle_targets {
        let r_max_f = (nt.bore_len * 0.35)
            .min((nt.r_turnover - nt.r_bore).max(2.0) * 0.85)
            .max(2.0);
        let rf = nozzle_fillet_r.min(r_max_f).max(2.0);
        let npts = sample_nozzle_surface(nt.r_bore, nt.bore_len, nt.r_turnover, rf, rf, 0.0);
        nozzles_area_m2 += revolved_surface_area_m2(&npts);
        if nt.is_manhole {
            nozzles_area_m2 += PI * nt.r_turnover * nt.r_turnover * 1e-6;
        }
        covered_nozzle_tags.push(nt.tag.clone());
    }

    let total_area_m2 = vessel_area_m2 + nozzles_area_m2;
    let mass_kg = total_area_m2 * (lin_thk * 1e-3) * lspec.density_kg_m3;

    let mut covered_head_ids: Vec<String> = Vec::new();
    if let Some(lh) = &left_head {
        covered_head_ids.push(lh.id.clone());
    }
    if let Some(rh) = &right_head {
        covered_head_ids.push(rh.id.clone());
    }

    let std_str = if is_rubber {
        "HG/T 20677-2013 / GB/T 18241.1-2014"
    } else {
        lspec.standard
    };

    params.insert("standard".into(), json!(std_str));
    params.insert("lining_code".into(), json!(lspec.code));
    params.insert("lining_name".into(), json!(lspec.name_cn));
    params.insert("thickness_mm".into(), json!(lin_thk));
    params.insert("lining_layers".into(), json!(layers));
    params.insert("base_layer_thickness_mm".into(), json!((base_thk * 10.0).round() / 10.0));
    params.insert("top_layer_thickness_mm".into(), json!((top_thk * 10.0).round() / 10.0));
    params.insert("corner_fillet_r_mm".into(), json!(corner_fillet_r));
    params.insert("nozzle_fillet_r_mm".into(), json!(nozzle_fillet_r));
    params.insert("cover_heads".into(), json!(cover_heads));
    params.insert("cover_nozzles".into(), json!(cover_nozzles));
    params.insert("covered_heads".into(), json!(covered_head_ids));
    params.insert("covered_nozzles".into(), json!(covered_nozzle_tags));
    params.insert("modeled_nozzle_count".into(), json!(modeled_nozzle_count));
    params.insert("lining_length_mm".into(), json!(x_end - x_start));
    params.insert("shell_area_m2".into(), json!((shell_only_area_m2 * 100.0).round() / 100.0));
    params.insert("heads_area_m2".into(), json!((heads_area_m2 * 100.0).round() / 100.0));
    params.insert("nozzles_area_m2".into(), json!((nozzles_area_m2 * 100.0).round() / 100.0));
    params.insert("lining_area_m2".into(), json!((total_area_m2 * 100.0).round() / 100.0));
    params.insert("mass_kg".into(), json!((mass_kg * 10.0).round() / 10.0));
    params.insert("with_vent_hole".into(), json!(with_vent));
    params.insert("vacuum_safe".into(), json!(lspec.vacuum_safe));
    params.insert("max_temp_c".into(), json!(lspec.max_temp_c));
    if let Some(bs) = boss_spec {
        params.insert("vent_hole_boss".into(), json!(bs.boss_spec));
    }

    let layer_tag = if layers >= 2 {
        format!("双层({base_thk:.1}+{top_thk:.1}mm)")
    } else {
        format!("单层δ{lin_thk:.1}mm")
    };
    let cov_tag = format!(
        "内转角R{corner_fillet_r:.0}·封头{}件·管口翻边{}处",
        covered_head_ids.len(),
        covered_nozzle_tags.len()
    );
    let spec_str = format!(
        "{std_str} {} {layer_tag} {cov_tag} ({total_area_m2:.2}m²){}",
        lspec.code,
        if with_vent { " (含Φ6检漏孔)" } else { "" }
    );

    Ok(LiningBuildOutput {
        component_name: cname,
        primary_body: bname,
        all_bodies,
        spec_str,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat_head_stub(id: &str, start_mm: f64, thk: f64, di: f64) -> AdjacentHead {
        AdjacentHead {
            id: id.into(),
            kind: "flat_head".into(),
            di_mm: di,
            thickness_mm: thk,
            straight_flange_mm: 0.0,
            crown_radius_mm: di,
            knuckle_radius_mm: 0.1 * di,
            slot: Slot {
                id: id.into(),
                start_mm,
                length_mm: thk,
            },
        }
    }

    #[test]
    fn double_layer_flat_head_vessel_lining_is_concentric_and_valid() {
        let lh = flat_head_stub("head_1", -10.0, 10.0, 3500.0);
        let rh = flat_head_stub("head_2", 6800.0, 10.0, 3500.0);
        let base = vessel_lining_layer_profile_xy(
            0.0,
            6800.0,
            1750.0,
            Some(&lh),
            Some(&rh),
            10.0,
            0.0,
            2.0,
        );
        let top = vessel_lining_layer_profile_xy(
            0.0,
            6800.0,
            1750.0,
            Some(&lh),
            Some(&rh),
            10.0,
            2.0,
            4.0,
        );
        assert!(base.len() >= 30 && top.len() >= 30);
        // 底层左平盖外表面贴 x=0，内表面在 x=2；面层外表面贴 x=2，内表面在 x=4
        assert!((base[0][0] - 0.0).abs() < 1e-6 && base[0][1] == 0.0);
        assert!((top[0][0] - 2.0).abs() < 1e-6 && top[0][1] == 0.0);
        assert!((top.last().unwrap()[0] - 4.0).abs() < 1e-6);
        // 所有点半径非负且不超出筒体内径
        for p in base.iter().chain(top.iter()) {
            assert!(p[1] >= 0.0 && p[1] <= 1750.0 + 1e-6);
        }
        // 总内表面积：筒体 π×3.5×6.8 ≈ 74.77 m² + 两平盖 2×π×1.75² ≈ 19.24 m² ≈ 94.0 m²（含圆角略小）
        let outer = sample_vessel_surface(0.0, 6800.0, 1750.0, Some(&lh), Some(&rh), 10.0, 0.0);
        let area = revolved_surface_area_m2(&outer);
        assert!(area > 93.0 && area < 95.0, "全包覆面积异常: {area:.2} m²");
    }

    #[test]
    fn nozzle_flange_turnover_has_dual_fillets_and_exact_layer_offsets() {
        let base = nozzle_lining_layer_profile_xy(75.0, 210.0, 115.0, 6.0, 0.0, 2.0);
        let top = nozzle_lining_layer_profile_xy(75.0, 210.0, 115.0, 6.0, 2.0, 4.0);
        assert!(base.len() >= 24 && top.len() >= 24);
        // 底层起点在容器内壁 x=0，面层起点在 x=-2；面层法兰端面翻边在 x=210+4=214 处
        assert!((base[0][0] - 0.0).abs() < 1e-6);
        assert!((top[0][0] - (-2.0)).abs() < 1e-6);
        let max_x_base = base.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
        let max_x_top = top.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
        assert!((max_x_base - 212.0).abs() < 1e-6);
        assert!((max_x_top - 214.0).abs() < 1e-6);
        // 内孔最小半径：底层 73 mm，面层 71 mm
        let min_y_base = base.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
        let min_y_top = top.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
        assert!((min_y_base - 73.0).abs() < 1e-6);
        assert!((min_y_top - 71.0).abs() < 1e-6);
    }

    #[test]
    fn rubber_lining_classification_matches_standards() {
        assert!(is_rubber_lining("IIR"));
        assert!(is_rubber_lining("NR"));
        assert!(is_rubber_lining("EPDM"));
        assert!(is_rubber_lining("RUBBER_LINED"));
        assert!(!is_rubber_lining("PTFE"));
        assert!(!is_rubber_lining("GLASS"));
    }

    #[test]
    fn five_mm_rubber_lining_defaults_to_three_plus_two_split() {
        // 5 mm 双层衬胶按国标胶板规格默认 3+2 mm（底层 3 mm + 面层 2 mm），4 mm 为 2+2，6 mm 为 3+3
        assert!((default_double_layer_base_mm(5.0, true) - 3.0).abs() < 1e-6);
        assert!((default_double_layer_base_mm(4.0, true) - 2.0).abs() < 1e-6);
        assert!((default_double_layer_base_mm(6.0, true) - 3.0).abs() < 1e-6);
        assert!((default_double_layer_base_mm(5.0, false) - 2.5).abs() < 1e-6);

        // 验证 3+2 mm 双层接管翻边轮廓：底层 [0, 3]，面层 [3, 5]
        let base = nozzle_lining_layer_profile_xy(75.0, 210.0, 115.0, 6.0, 0.0, 3.0);
        let top = nozzle_lining_layer_profile_xy(75.0, 210.0, 115.0, 6.0, 3.0, 5.0);
        let max_x_base = base.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
        let max_x_top = top.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
        let min_y_base = base.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
        let min_y_top = top.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
        assert!((max_x_base - 213.0).abs() < 1e-6);
        assert!((max_x_top - 215.0).abs() < 1e-6);
        assert!((min_y_base - 72.0).abs() < 1e-6);
        assert!((min_y_top - 70.0).abs() < 1e-6);
    }
}
