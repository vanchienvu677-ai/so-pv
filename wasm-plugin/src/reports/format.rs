//! 报表格式化与基础数据结构（BOM / 管口表共用）。

use serde::{Deserialize, Serialize};

pub(crate) fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

pub(crate) fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

pub(crate) fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

pub(crate) fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// GB/T 6170 六角螺母单件理论质量（kg），复用 `cad_ops::hex_nut_dims_mm` 覆盖 M10~M68 全规格。
pub(crate) fn hex_nut_mass_kg(bolt_dia_mm: f64) -> f64 {
    let (s, m) = crate::core::cad_ops::hex_nut_dims_mm(bolt_dia_mm);
    let hex_area = 0.866_025_403_784_438_6 * s * s;
    let hole_area = std::f64::consts::PI * (bolt_dia_mm * 0.5).powi(2);
    (hex_area - hole_area).max(0.0) * m * 7.85e-6
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BomRow {
    pub item_no: usize,
    pub id: String,
    pub category: String,
    pub name: String,
    pub spec: String,
    pub standard: String,
    pub material: String,
    pub qty: u32,
    pub unit_mass_kg: f64,
    pub total_mass_kg: f64,
    pub blank_note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NozzleRow {
    pub tag: String,
    pub purpose: String,
    pub dn: f64,
    pub pipe_series: String,
    pub pipe_spec: String,
    pub flange_standard: String,
    pub pressure_rating: String,
    pub flange_type: String,
    pub facing: String,
    pub parent_id: String,
    pub axial_mm: f64,
    pub angle_deg: f64,
    pub projection_mm: f64,
    pub inner_protrusion_mm: f64,
    pub outer_arc_mm: f64,
    pub inner_arc_mm: f64,
    pub opening_status: String,
    pub material: String,
}
