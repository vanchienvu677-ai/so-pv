//! 钢制对焊管件（三通/异径管/管帽）、8字盲板与管法兰常用垫片标准数据表。
//!
//! 覆盖标准：
//! - `GB/T 12459-2025` 表 8 等径三通（DN15~DN1200，24 档，含 DN1200 支管中心至端面 M=838）
//! - `GB/T 12459-2025` 表 10 同心/偏心异径管（大小头，高频 42 档）
//! - `GB/T 12459-2025` 表 11 对焊管帽（DN15~DN1200，24 档，含厚壁极限壁厚与 E1）
//! - `HG/T 21547-2016` 管道用钢制 8 字盲板（RF 突面，PN16 / PN40，35 档）
//! - `HG/T 20606-2009` 管法兰用非金属平垫片（RF 型，PN16 / PN40，35 档）
//! - `HG/T 20610-2009` 管法兰用金属缠绕垫片（D 型带内外环，PN16 / PN40，35 档）

use serde::Serialize;

/// GB/T 12459-2025 表 8 钢制对焊等径三通规格。
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct TeeSpec {
    pub standard: &'static str,
    pub dn_mm: u32,
    pub od_series_i_mm: f64,
    pub od_series_ii_mm: f64,
    /// 主管中心至端面尺寸 C (mm)
    pub center_to_end_c_mm: f64,
    /// 支管中心至端面尺寸 M (mm)（DN15~DN1000 等于 C；DN1200 为 838 mm）
    pub branch_to_end_m_mm: f64,
}

pub const TEE_SPECS: &[TeeSpec] = &[
    TeeSpec { standard: "GB/T 12459-2025", dn_mm: 15, od_series_i_mm: 21.3, od_series_ii_mm: 18.0, center_to_end_c_mm: 25.0, branch_to_end_m_mm: 25.0 },
    TeeSpec { standard: "GB/T 12459-2025", dn_mm: 20, od_series_i_mm: 26.9, od_series_ii_mm: 25.0, center_to_end_c_mm: 29.0, branch_to_end_m_mm: 29.0 },
    TeeSpec { standard: "GB/T 12459-2025", dn_mm: 25, od_series_i_mm: 33.7, od_series_ii_mm: 32.0, center_to_end_c_mm: 38.0, branch_to_end_m_mm: 38.0 },
    TeeSpec { standard: "GB/T 12459-2025", dn_mm: 32, od_series_i_mm: 42.4, od_series_ii_mm: 38.0, center_to_end_c_mm: 48.0, branch_to_end_m_mm: 48.0 },
    TeeSpec { standard: "GB/T 12459-2025", dn_mm: 40, od_series_i_mm: 48.3, od_series_ii_mm: 45.0, center_to_end_c_mm: 57.0, branch_to_end_m_mm: 57.0 },
    TeeSpec { standard: "GB/T 12459-2025", dn_mm: 50, od_series_i_mm: 60.3, od_series_ii_mm: 57.0, center_to_end_c_mm: 64.0, branch_to_end_m_mm: 64.0 },
    TeeSpec { standard: "GB/T 12459-2025", dn_mm: 65, od_series_i_mm: 73.0, od_series_ii_mm: 76.0, center_to_end_c_mm: 76.0, branch_to_end_m_mm: 76.0 },
    TeeSpec { standard: "GB/T 12459-2025", dn_mm: 80, od_series_i_mm: 88.9, od_series_ii_mm: 89.0, center_to_end_c_mm: 86.0, branch_to_end_m_mm: 86.0 },
    TeeSpec { standard: "GB/T 12459-2025", dn_mm: 100, od_series_i_mm: 114.3, od_series_ii_mm: 108.0, center_to_end_c_mm: 105.0, branch_to_end_m_mm: 105.0 },
    TeeSpec { standard: "GB/T 12459-2025", dn_mm: 125, od_series_i_mm: 141.3, od_series_ii_mm: 133.0, center_to_end_c_mm: 124.0, branch_to_end_m_mm: 124.0 },
    TeeSpec { standard: "GB/T 12459-2025", dn_mm: 150, od_series_i_mm: 168.3, od_series_ii_mm: 159.0, center_to_end_c_mm: 143.0, branch_to_end_m_mm: 143.0 },
    TeeSpec { standard: "GB/T 12459-2025", dn_mm: 200, od_series_i_mm: 219.1, od_series_ii_mm: 219.0, center_to_end_c_mm: 178.0, branch_to_end_m_mm: 178.0 },
    TeeSpec { standard: "GB/T 12459-2025", dn_mm: 250, od_series_i_mm: 273.0, od_series_ii_mm: 273.0, center_to_end_c_mm: 216.0, branch_to_end_m_mm: 216.0 },
    TeeSpec { standard: "GB/T 12459-2025", dn_mm: 300, od_series_i_mm: 323.9, od_series_ii_mm: 325.0, center_to_end_c_mm: 254.0, branch_to_end_m_mm: 254.0 },
    TeeSpec { standard: "GB/T 12459-2025", dn_mm: 350, od_series_i_mm: 355.6, od_series_ii_mm: 377.0, center_to_end_c_mm: 279.0, branch_to_end_m_mm: 279.0 },
    TeeSpec { standard: "GB/T 12459-2025", dn_mm: 400, od_series_i_mm: 406.4, od_series_ii_mm: 426.0, center_to_end_c_mm: 305.0, branch_to_end_m_mm: 305.0 },
    TeeSpec { standard: "GB/T 12459-2025", dn_mm: 450, od_series_i_mm: 457.0, od_series_ii_mm: 480.0, center_to_end_c_mm: 343.0, branch_to_end_m_mm: 343.0 },
    TeeSpec { standard: "GB/T 12459-2025", dn_mm: 500, od_series_i_mm: 508.0, od_series_ii_mm: 530.0, center_to_end_c_mm: 381.0, branch_to_end_m_mm: 381.0 },
    TeeSpec { standard: "GB/T 12459-2025", dn_mm: 600, od_series_i_mm: 610.0, od_series_ii_mm: 630.0, center_to_end_c_mm: 432.0, branch_to_end_m_mm: 432.0 },
    TeeSpec { standard: "GB/T 12459-2025", dn_mm: 700, od_series_i_mm: 711.0, od_series_ii_mm: 720.0, center_to_end_c_mm: 521.0, branch_to_end_m_mm: 521.0 },
    TeeSpec { standard: "GB/T 12459-2025", dn_mm: 800, od_series_i_mm: 813.0, od_series_ii_mm: 820.0, center_to_end_c_mm: 597.0, branch_to_end_m_mm: 597.0 },
    TeeSpec { standard: "GB/T 12459-2025", dn_mm: 900, od_series_i_mm: 914.0, od_series_ii_mm: 0.0, center_to_end_c_mm: 673.0, branch_to_end_m_mm: 673.0 },
    TeeSpec { standard: "GB/T 12459-2025", dn_mm: 1000, od_series_i_mm: 1016.0, od_series_ii_mm: 0.0, center_to_end_c_mm: 749.0, branch_to_end_m_mm: 749.0 },
    TeeSpec { standard: "GB/T 12459-2025", dn_mm: 1200, od_series_i_mm: 1219.0, od_series_ii_mm: 0.0, center_to_end_c_mm: 889.0, branch_to_end_m_mm: 838.0 },
];

pub fn find_tee(dn_mm: u32) -> Option<&'static TeeSpec> {
    TEE_SPECS.iter().find(|r| r.dn_mm == dn_mm)
}

/// GB/T 12459-2025 表 10 同心/偏心异径管（大小头）规格。
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ReducerSpec {
    pub standard: &'static str,
    pub large_dn_mm: u32,
    pub small_dn_mm: u32,
    pub large_od_i_mm: f64,
    pub small_od_i_mm: f64,
    /// 端面至端面结构长度 H (mm)
    pub length_h_mm: f64,
}

pub const REDUCER_SPECS: &[ReducerSpec] = &[
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 25, small_dn_mm: 20, large_od_i_mm: 33.7, small_od_i_mm: 26.9, length_h_mm: 51.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 25, small_dn_mm: 15, large_od_i_mm: 33.7, small_od_i_mm: 21.3, length_h_mm: 51.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 32, small_dn_mm: 25, large_od_i_mm: 42.4, small_od_i_mm: 33.7, length_h_mm: 51.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 32, small_dn_mm: 20, large_od_i_mm: 42.4, small_od_i_mm: 26.9, length_h_mm: 51.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 40, small_dn_mm: 32, large_od_i_mm: 48.3, small_od_i_mm: 42.4, length_h_mm: 64.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 40, small_dn_mm: 25, large_od_i_mm: 48.3, small_od_i_mm: 33.7, length_h_mm: 64.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 50, small_dn_mm: 40, large_od_i_mm: 60.3, small_od_i_mm: 48.3, length_h_mm: 76.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 50, small_dn_mm: 32, large_od_i_mm: 60.3, small_od_i_mm: 42.4, length_h_mm: 76.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 50, small_dn_mm: 25, large_od_i_mm: 60.3, small_od_i_mm: 33.7, length_h_mm: 76.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 65, small_dn_mm: 50, large_od_i_mm: 73.0, small_od_i_mm: 60.3, length_h_mm: 89.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 65, small_dn_mm: 40, large_od_i_mm: 73.0, small_od_i_mm: 48.3, length_h_mm: 89.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 80, small_dn_mm: 65, large_od_i_mm: 88.9, small_od_i_mm: 73.0, length_h_mm: 89.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 80, small_dn_mm: 50, large_od_i_mm: 88.9, small_od_i_mm: 60.3, length_h_mm: 89.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 80, small_dn_mm: 40, large_od_i_mm: 88.9, small_od_i_mm: 48.3, length_h_mm: 89.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 100, small_dn_mm: 80, large_od_i_mm: 114.3, small_od_i_mm: 88.9, length_h_mm: 102.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 100, small_dn_mm: 65, large_od_i_mm: 114.3, small_od_i_mm: 73.0, length_h_mm: 102.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 100, small_dn_mm: 50, large_od_i_mm: 114.3, small_od_i_mm: 60.3, length_h_mm: 102.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 125, small_dn_mm: 100, large_od_i_mm: 141.3, small_od_i_mm: 114.3, length_h_mm: 127.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 125, small_dn_mm: 80, large_od_i_mm: 141.3, small_od_i_mm: 88.9, length_h_mm: 127.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 150, small_dn_mm: 125, large_od_i_mm: 168.3, small_od_i_mm: 141.3, length_h_mm: 140.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 150, small_dn_mm: 100, large_od_i_mm: 168.3, small_od_i_mm: 114.3, length_h_mm: 140.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 150, small_dn_mm: 80, large_od_i_mm: 168.3, small_od_i_mm: 88.9, length_h_mm: 140.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 200, small_dn_mm: 150, large_od_i_mm: 219.1, small_od_i_mm: 168.3, length_h_mm: 152.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 200, small_dn_mm: 125, large_od_i_mm: 219.1, small_od_i_mm: 141.3, length_h_mm: 152.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 200, small_dn_mm: 100, large_od_i_mm: 219.1, small_od_i_mm: 114.3, length_h_mm: 152.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 250, small_dn_mm: 200, large_od_i_mm: 273.0, small_od_i_mm: 219.1, length_h_mm: 178.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 250, small_dn_mm: 150, large_od_i_mm: 273.0, small_od_i_mm: 168.3, length_h_mm: 178.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 300, small_dn_mm: 250, large_od_i_mm: 323.9, small_od_i_mm: 273.0, length_h_mm: 203.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 300, small_dn_mm: 200, large_od_i_mm: 323.9, small_od_i_mm: 219.1, length_h_mm: 203.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 300, small_dn_mm: 150, large_od_i_mm: 323.9, small_od_i_mm: 168.3, length_h_mm: 203.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 350, small_dn_mm: 300, large_od_i_mm: 355.6, small_od_i_mm: 323.9, length_h_mm: 330.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 350, small_dn_mm: 250, large_od_i_mm: 355.6, small_od_i_mm: 273.0, length_h_mm: 330.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 400, small_dn_mm: 350, large_od_i_mm: 406.4, small_od_i_mm: 355.6, length_h_mm: 356.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 400, small_dn_mm: 300, large_od_i_mm: 406.4, small_od_i_mm: 323.9, length_h_mm: 356.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 400, small_dn_mm: 250, large_od_i_mm: 406.4, small_od_i_mm: 273.0, length_h_mm: 356.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 450, small_dn_mm: 400, large_od_i_mm: 457.0, small_od_i_mm: 406.4, length_h_mm: 381.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 450, small_dn_mm: 350, large_od_i_mm: 457.0, small_od_i_mm: 355.6, length_h_mm: 381.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 500, small_dn_mm: 450, large_od_i_mm: 508.0, small_od_i_mm: 457.0, length_h_mm: 508.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 500, small_dn_mm: 400, large_od_i_mm: 508.0, small_od_i_mm: 406.4, length_h_mm: 508.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 500, small_dn_mm: 300, large_od_i_mm: 508.0, small_od_i_mm: 323.9, length_h_mm: 508.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 600, small_dn_mm: 500, large_od_i_mm: 610.0, small_od_i_mm: 508.0, length_h_mm: 508.0 },
    ReducerSpec { standard: "GB/T 12459-2025", large_dn_mm: 600, small_dn_mm: 400, large_od_i_mm: 610.0, small_od_i_mm: 406.4, length_h_mm: 508.0 },
];

pub fn find_reducer(large_dn_mm: u32, small_dn_mm: u32) -> Option<&'static ReducerSpec> {
    REDUCER_SPECS
        .iter()
        .find(|r| r.large_dn_mm == large_dn_mm && r.small_dn_mm == small_dn_mm)
}

/// GB/T 12459-2025 表 11 钢制对焊管帽规格（含厚壁极限壁厚与 E1）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct PipeCapSpec {
    pub standard: &'static str,
    pub dn_mm: u32,
    pub od_series_i_mm: f64,
    pub od_series_ii_mm: f64,
    /// 常规壁厚管帽总长度 E (mm)
    pub length_e_mm: f64,
    /// 常规总长 E 适用的极限壁厚 (mm)；无单独厚壁档位时为 0.0
    pub limit_thickness_mm: f64,
    /// 壁厚大于 limit_thickness_mm 时的厚壁管帽总长度 E1 (mm)
    pub thick_length_e1_mm: f64,
}

pub const PIPE_CAP_SPECS: &[PipeCapSpec] = &[
    PipeCapSpec { standard: "GB/T 12459-2025", dn_mm: 15, od_series_i_mm: 21.3, od_series_ii_mm: 18.0, length_e_mm: 25.0, limit_thickness_mm: 0.0, thick_length_e1_mm: 25.0 },
    PipeCapSpec { standard: "GB/T 12459-2025", dn_mm: 20, od_series_i_mm: 26.9, od_series_ii_mm: 25.0, length_e_mm: 25.0, limit_thickness_mm: 0.0, thick_length_e1_mm: 25.0 },
    PipeCapSpec { standard: "GB/T 12459-2025", dn_mm: 25, od_series_i_mm: 33.7, od_series_ii_mm: 32.0, length_e_mm: 38.0, limit_thickness_mm: 0.0, thick_length_e1_mm: 38.0 },
    PipeCapSpec { standard: "GB/T 12459-2025", dn_mm: 32, od_series_i_mm: 42.4, od_series_ii_mm: 38.0, length_e_mm: 38.0, limit_thickness_mm: 0.0, thick_length_e1_mm: 38.0 },
    PipeCapSpec { standard: "GB/T 12459-2025", dn_mm: 40, od_series_i_mm: 48.3, od_series_ii_mm: 45.0, length_e_mm: 38.0, limit_thickness_mm: 0.0, thick_length_e1_mm: 38.0 },
    PipeCapSpec { standard: "GB/T 12459-2025", dn_mm: 50, od_series_i_mm: 60.3, od_series_ii_mm: 57.0, length_e_mm: 38.0, limit_thickness_mm: 5.59, thick_length_e1_mm: 44.0 },
    PipeCapSpec { standard: "GB/T 12459-2025", dn_mm: 65, od_series_i_mm: 73.0, od_series_ii_mm: 76.0, length_e_mm: 38.0, limit_thickness_mm: 7.11, thick_length_e1_mm: 51.0 },
    PipeCapSpec { standard: "GB/T 12459-2025", dn_mm: 80, od_series_i_mm: 88.9, od_series_ii_mm: 89.0, length_e_mm: 51.0, limit_thickness_mm: 7.62, thick_length_e1_mm: 64.0 },
    PipeCapSpec { standard: "GB/T 12459-2025", dn_mm: 100, od_series_i_mm: 114.3, od_series_ii_mm: 108.0, length_e_mm: 64.0, limit_thickness_mm: 8.64, thick_length_e1_mm: 76.0 },
    PipeCapSpec { standard: "GB/T 12459-2025", dn_mm: 125, od_series_i_mm: 141.3, od_series_ii_mm: 133.0, length_e_mm: 76.0, limit_thickness_mm: 9.65, thick_length_e1_mm: 89.0 },
    PipeCapSpec { standard: "GB/T 12459-2025", dn_mm: 150, od_series_i_mm: 168.3, od_series_ii_mm: 159.0, length_e_mm: 89.0, limit_thickness_mm: 10.92, thick_length_e1_mm: 102.0 },
    PipeCapSpec { standard: "GB/T 12459-2025", dn_mm: 200, od_series_i_mm: 219.1, od_series_ii_mm: 219.0, length_e_mm: 102.0, limit_thickness_mm: 12.70, thick_length_e1_mm: 127.0 },
    PipeCapSpec { standard: "GB/T 12459-2025", dn_mm: 250, od_series_i_mm: 273.0, od_series_ii_mm: 273.0, length_e_mm: 127.0, limit_thickness_mm: 12.70, thick_length_e1_mm: 152.0 },
    PipeCapSpec { standard: "GB/T 12459-2025", dn_mm: 300, od_series_i_mm: 323.9, od_series_ii_mm: 325.0, length_e_mm: 152.0, limit_thickness_mm: 12.70, thick_length_e1_mm: 178.0 },
    PipeCapSpec { standard: "GB/T 12459-2025", dn_mm: 350, od_series_i_mm: 355.6, od_series_ii_mm: 377.0, length_e_mm: 165.0, limit_thickness_mm: 12.70, thick_length_e1_mm: 191.0 },
    PipeCapSpec { standard: "GB/T 12459-2025", dn_mm: 400, od_series_i_mm: 406.4, od_series_ii_mm: 426.0, length_e_mm: 178.0, limit_thickness_mm: 12.70, thick_length_e1_mm: 203.0 },
    PipeCapSpec { standard: "GB/T 12459-2025", dn_mm: 450, od_series_i_mm: 457.0, od_series_ii_mm: 480.0, length_e_mm: 203.0, limit_thickness_mm: 12.70, thick_length_e1_mm: 229.0 },
    PipeCapSpec { standard: "GB/T 12459-2025", dn_mm: 500, od_series_i_mm: 508.0, od_series_ii_mm: 530.0, length_e_mm: 229.0, limit_thickness_mm: 12.70, thick_length_e1_mm: 254.0 },
    PipeCapSpec { standard: "GB/T 12459-2025", dn_mm: 600, od_series_i_mm: 610.0, od_series_ii_mm: 630.0, length_e_mm: 267.0, limit_thickness_mm: 12.70, thick_length_e1_mm: 305.0 },
    PipeCapSpec { standard: "GB/T 12459-2025", dn_mm: 700, od_series_i_mm: 711.0, od_series_ii_mm: 720.0, length_e_mm: 267.0, limit_thickness_mm: 0.0, thick_length_e1_mm: 267.0 },
    PipeCapSpec { standard: "GB/T 12459-2025", dn_mm: 800, od_series_i_mm: 813.0, od_series_ii_mm: 820.0, length_e_mm: 267.0, limit_thickness_mm: 0.0, thick_length_e1_mm: 267.0 },
    PipeCapSpec { standard: "GB/T 12459-2025", dn_mm: 900, od_series_i_mm: 914.0, od_series_ii_mm: 0.0, length_e_mm: 267.0, limit_thickness_mm: 0.0, thick_length_e1_mm: 267.0 },
    PipeCapSpec { standard: "GB/T 12459-2025", dn_mm: 1000, od_series_i_mm: 1016.0, od_series_ii_mm: 0.0, length_e_mm: 305.0, limit_thickness_mm: 0.0, thick_length_e1_mm: 305.0 },
    PipeCapSpec { standard: "GB/T 12459-2025", dn_mm: 1200, od_series_i_mm: 1219.0, od_series_ii_mm: 0.0, length_e_mm: 343.0, limit_thickness_mm: 0.0, thick_length_e1_mm: 343.0 },
];

pub fn find_pipe_cap(dn_mm: u32) -> Option<&'static PipeCapSpec> {
    PIPE_CAP_SPECS.iter().find(|r| r.dn_mm == dn_mm)
}

/// HG/T 21547-2016 管道用钢制 8 字盲板（RF 突面型，PN16 / PN40）规格。
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct SpectacleBlindSpec {
    pub standard: &'static str,
    pub pn_bar: u32,
    pub dn_mm: u32,
    /// 垫环通孔内径 B (mm)
    pub inner_d_mm: f64,
    /// 盲板/垫环外径 D (mm)，严格小于配对法兰螺栓孔内切圆 K - L
    pub outer_d_mm: f64,
    /// 两圆中心距 A (mm)
    pub center_dist_a_mm: f64,
    /// 盲板名义厚度 t (mm)
    pub thickness_t_mm: f64,
    /// 连接板宽 W (mm)
    pub web_width_mm: f64,
    /// 精确实体理论质量 (kg，按碳钢 7850 kg/m³，扣除 W≥50 的 Φ16 孔)
    pub unit_weight_kg: f64,
}

pub const SPECTACLE_BLIND_SPECS: &[SpectacleBlindSpec] = &[
    // PN16 (兼容 PN10 常用档位，DN15~DN600)
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 16, dn_mm: 15, inner_d_mm: 16.0, outer_d_mm: 50.0, center_dist_a_mm: 65.0, thickness_t_mm: 4.0, web_width_mm: 32.0, unit_weight_kg: 0.14 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 16, dn_mm: 20, inner_d_mm: 21.0, outer_d_mm: 60.0, center_dist_a_mm: 75.0, thickness_t_mm: 4.0, web_width_mm: 32.0, unit_weight_kg: 0.18 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 16, dn_mm: 25, inner_d_mm: 27.0, outer_d_mm: 70.0, center_dist_a_mm: 85.0, thickness_t_mm: 4.0, web_width_mm: 35.0, unit_weight_kg: 0.24 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 16, dn_mm: 32, inner_d_mm: 35.0, outer_d_mm: 81.0, center_dist_a_mm: 100.0, thickness_t_mm: 5.0, web_width_mm: 38.0, unit_weight_kg: 0.40 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 16, dn_mm: 40, inner_d_mm: 41.0, outer_d_mm: 91.0, center_dist_a_mm: 110.0, thickness_t_mm: 5.0, web_width_mm: 40.0, unit_weight_kg: 0.49 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 16, dn_mm: 50, inner_d_mm: 53.0, outer_d_mm: 106.0, center_dist_a_mm: 125.0, thickness_t_mm: 6.0, web_width_mm: 45.0, unit_weight_kg: 0.77 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 16, dn_mm: 65, inner_d_mm: 66.0, outer_d_mm: 126.0, center_dist_a_mm: 145.0, thickness_t_mm: 6.0, web_width_mm: 48.0, unit_weight_kg: 1.06 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 16, dn_mm: 80, inner_d_mm: 78.0, outer_d_mm: 141.0, center_dist_a_mm: 160.0, thickness_t_mm: 8.0, web_width_mm: 50.0, unit_weight_kg: 1.72 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 16, dn_mm: 100, inner_d_mm: 102.0, outer_d_mm: 161.0, center_dist_a_mm: 180.0, thickness_t_mm: 8.0, web_width_mm: 55.0, unit_weight_kg: 2.11 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 16, dn_mm: 125, inner_d_mm: 128.0, outer_d_mm: 191.0, center_dist_a_mm: 210.0, thickness_t_mm: 10.0, web_width_mm: 60.0, unit_weight_kg: 3.58 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 16, dn_mm: 150, inner_d_mm: 154.0, outer_d_mm: 217.0, center_dist_a_mm: 240.0, thickness_t_mm: 12.0, web_width_mm: 65.0, unit_weight_kg: 5.36 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 16, dn_mm: 200, inner_d_mm: 203.0, outer_d_mm: 272.0, center_dist_a_mm: 295.0, thickness_t_mm: 14.0, web_width_mm: 75.0, unit_weight_kg: 9.41 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 16, dn_mm: 250, inner_d_mm: 255.0, outer_d_mm: 328.0, center_dist_a_mm: 355.0, thickness_t_mm: 16.0, web_width_mm: 80.0, unit_weight_kg: 15.1 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 16, dn_mm: 300, inner_d_mm: 305.0, outer_d_mm: 383.0, center_dist_a_mm: 410.0, thickness_t_mm: 20.0, web_width_mm: 90.0, unit_weight_kg: 25.1 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 16, dn_mm: 350, inner_d_mm: 337.0, outer_d_mm: 443.0, center_dist_a_mm: 470.0, thickness_t_mm: 22.0, web_width_mm: 95.0, unit_weight_kg: 38.3 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 16, dn_mm: 400, inner_d_mm: 387.0, outer_d_mm: 494.0, center_dist_a_mm: 525.0, thickness_t_mm: 26.0, web_width_mm: 100.0, unit_weight_kg: 54.9 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 16, dn_mm: 450, inner_d_mm: 438.0, outer_d_mm: 554.0, center_dist_a_mm: 585.0, thickness_t_mm: 28.0, web_width_mm: 105.0, unit_weight_kg: 73.6 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 16, dn_mm: 500, inner_d_mm: 489.0, outer_d_mm: 616.0, center_dist_a_mm: 650.0, thickness_t_mm: 32.0, web_width_mm: 110.0, unit_weight_kg: 103.5 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 16, dn_mm: 600, inner_d_mm: 590.0, outer_d_mm: 733.0, center_dist_a_mm: 770.0, thickness_t_mm: 38.0, web_width_mm: 120.0, unit_weight_kg: 171.6 },
    // PN40 (兼容 PN25 常用档位，DN15~DN400)
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 40, dn_mm: 15, inner_d_mm: 16.0, outer_d_mm: 50.0, center_dist_a_mm: 65.0, thickness_t_mm: 4.0, web_width_mm: 32.0, unit_weight_kg: 0.14 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 40, dn_mm: 20, inner_d_mm: 21.0, outer_d_mm: 60.0, center_dist_a_mm: 75.0, thickness_t_mm: 5.0, web_width_mm: 32.0, unit_weight_kg: 0.23 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 40, dn_mm: 25, inner_d_mm: 27.0, outer_d_mm: 70.0, center_dist_a_mm: 85.0, thickness_t_mm: 6.0, web_width_mm: 35.0, unit_weight_kg: 0.37 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 40, dn_mm: 32, inner_d_mm: 35.0, outer_d_mm: 81.0, center_dist_a_mm: 100.0, thickness_t_mm: 6.0, web_width_mm: 38.0, unit_weight_kg: 0.48 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 40, dn_mm: 40, inner_d_mm: 41.0, outer_d_mm: 91.0, center_dist_a_mm: 110.0, thickness_t_mm: 8.0, web_width_mm: 40.0, unit_weight_kg: 0.79 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 40, dn_mm: 50, inner_d_mm: 53.0, outer_d_mm: 106.0, center_dist_a_mm: 125.0, thickness_t_mm: 8.0, web_width_mm: 45.0, unit_weight_kg: 1.03 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 40, dn_mm: 65, inner_d_mm: 66.0, outer_d_mm: 126.0, center_dist_a_mm: 145.0, thickness_t_mm: 10.0, web_width_mm: 48.0, unit_weight_kg: 1.77 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 40, dn_mm: 80, inner_d_mm: 78.0, outer_d_mm: 141.0, center_dist_a_mm: 160.0, thickness_t_mm: 10.0, web_width_mm: 50.0, unit_weight_kg: 2.15 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 40, dn_mm: 100, inner_d_mm: 102.0, outer_d_mm: 167.0, center_dist_a_mm: 190.0, thickness_t_mm: 12.0, web_width_mm: 55.0, unit_weight_kg: 3.47 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 40, dn_mm: 125, inner_d_mm: 128.0, outer_d_mm: 193.0, center_dist_a_mm: 220.0, thickness_t_mm: 14.0, web_width_mm: 60.0, unit_weight_kg: 5.19 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 40, dn_mm: 150, inner_d_mm: 154.0, outer_d_mm: 223.0, center_dist_a_mm: 250.0, thickness_t_mm: 16.0, web_width_mm: 65.0, unit_weight_kg: 7.69 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 40, dn_mm: 200, inner_d_mm: 203.0, outer_d_mm: 289.0, center_dist_a_mm: 320.0, thickness_t_mm: 22.0, web_width_mm: 75.0, unit_weight_kg: 17.5 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 40, dn_mm: 250, inner_d_mm: 255.0, outer_d_mm: 351.0, center_dist_a_mm: 385.0, thickness_t_mm: 26.0, web_width_mm: 85.0, unit_weight_kg: 29.7 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 40, dn_mm: 300, inner_d_mm: 305.0, outer_d_mm: 416.0, center_dist_a_mm: 450.0, thickness_t_mm: 32.0, web_width_mm: 95.0, unit_weight_kg: 50.8 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 40, dn_mm: 350, inner_d_mm: 337.0, outer_d_mm: 473.0, center_dist_a_mm: 510.0, thickness_t_mm: 36.0, web_width_mm: 100.0, unit_weight_kg: 75.2 },
    SpectacleBlindSpec { standard: "HG/T 21547-2016", pn_bar: 40, dn_mm: 400, inner_d_mm: 387.0, outer_d_mm: 545.0, center_dist_a_mm: 585.0, thickness_t_mm: 42.0, web_width_mm: 110.0, unit_weight_kg: 116.6 },
];

pub fn find_spectacle_blind(dn_mm: u32, pn_bar: u32) -> Option<&'static SpectacleBlindSpec> {
    let target_pn = if pn_bar <= 16 { 16 } else { 40 };
    SPECTACLE_BLIND_SPECS
        .iter()
        .find(|r| r.pn_bar == target_pn && r.dn_mm == dn_mm)
}

/// 管法兰常用垫片规格（HG/T 20606-2009 非金属平垫片 RF 型 & HG/T 20610-2009 金属缠绕垫片 D 型）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct PipeFlangeGasketSpec {
    pub standard: &'static str,
    /// `"NONMETAL_RF"` (HG/T 20606-2009) | `"SPIRAL_D"` (HG/T 20610-2009 带内外环)
    pub gasket_kind: &'static str,
    pub pn_bar: u32,
    pub dn_mm: u32,
    /// 内径 d1（非金属平垫为通孔内径；缠绕垫为内环内径）
    pub inner_d1_mm: f64,
    /// 密封元件内径 d2（非金属平垫同 d1）
    pub sealing_d2_mm: f64,
    /// 密封元件外径 d3（非金属平垫同外径）
    pub sealing_d3_mm: f64,
    /// 外定位环外径 d4（非金属平垫同外径），严格小于螺栓孔内切圆 K - L
    pub outer_d4_mm: f64,
    /// 名义厚度 (mm)：非金属平垫 DN≤300 推荐 1.5 mm、DN≥350 取 3.0 mm；金属缠绕垫 4.5 mm
    pub thickness_mm: f64,
}

pub const PIPE_FLANGE_GASKET_SPECS: &[PipeFlangeGasketSpec] = &[
    // ---- HG/T 20606-2009 表 4.0.2-2 非金属平垫片 RF 型 (PN16, DN15~DN600) ----
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 16, dn_mm: 15, inner_d1_mm: 22.0, sealing_d2_mm: 22.0, sealing_d3_mm: 51.0, outer_d4_mm: 51.0, thickness_mm: 1.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 16, dn_mm: 20, inner_d1_mm: 27.0, sealing_d2_mm: 27.0, sealing_d3_mm: 61.0, outer_d4_mm: 61.0, thickness_mm: 1.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 16, dn_mm: 25, inner_d1_mm: 34.0, sealing_d2_mm: 34.0, sealing_d3_mm: 71.0, outer_d4_mm: 71.0, thickness_mm: 1.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 16, dn_mm: 32, inner_d1_mm: 43.0, sealing_d2_mm: 43.0, sealing_d3_mm: 82.0, outer_d4_mm: 82.0, thickness_mm: 1.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 16, dn_mm: 40, inner_d1_mm: 49.0, sealing_d2_mm: 49.0, sealing_d3_mm: 92.0, outer_d4_mm: 92.0, thickness_mm: 1.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 16, dn_mm: 50, inner_d1_mm: 61.0, sealing_d2_mm: 61.0, sealing_d3_mm: 107.0, outer_d4_mm: 107.0, thickness_mm: 1.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 16, dn_mm: 65, inner_d1_mm: 77.0, sealing_d2_mm: 77.0, sealing_d3_mm: 127.0, outer_d4_mm: 127.0, thickness_mm: 1.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 16, dn_mm: 80, inner_d1_mm: 89.0, sealing_d2_mm: 89.0, sealing_d3_mm: 142.0, outer_d4_mm: 142.0, thickness_mm: 1.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 16, dn_mm: 100, inner_d1_mm: 115.0, sealing_d2_mm: 115.0, sealing_d3_mm: 162.0, outer_d4_mm: 162.0, thickness_mm: 1.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 16, dn_mm: 125, inner_d1_mm: 141.0, sealing_d2_mm: 141.0, sealing_d3_mm: 192.0, outer_d4_mm: 192.0, thickness_mm: 1.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 16, dn_mm: 150, inner_d1_mm: 169.0, sealing_d2_mm: 169.0, sealing_d3_mm: 218.0, outer_d4_mm: 218.0, thickness_mm: 1.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 16, dn_mm: 200, inner_d1_mm: 220.0, sealing_d2_mm: 220.0, sealing_d3_mm: 273.0, outer_d4_mm: 273.0, thickness_mm: 1.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 16, dn_mm: 250, inner_d1_mm: 273.0, sealing_d2_mm: 273.0, sealing_d3_mm: 329.0, outer_d4_mm: 329.0, thickness_mm: 1.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 16, dn_mm: 300, inner_d1_mm: 324.0, sealing_d2_mm: 324.0, sealing_d3_mm: 384.0, outer_d4_mm: 384.0, thickness_mm: 1.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 16, dn_mm: 350, inner_d1_mm: 377.0, sealing_d2_mm: 377.0, sealing_d3_mm: 444.0, outer_d4_mm: 444.0, thickness_mm: 3.0 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 16, dn_mm: 400, inner_d1_mm: 426.0, sealing_d2_mm: 426.0, sealing_d3_mm: 495.0, outer_d4_mm: 495.0, thickness_mm: 3.0 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 16, dn_mm: 450, inner_d1_mm: 480.0, sealing_d2_mm: 480.0, sealing_d3_mm: 555.0, outer_d4_mm: 555.0, thickness_mm: 3.0 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 16, dn_mm: 500, inner_d1_mm: 530.0, sealing_d2_mm: 530.0, sealing_d3_mm: 617.0, outer_d4_mm: 617.0, thickness_mm: 3.0 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 16, dn_mm: 600, inner_d1_mm: 630.0, sealing_d2_mm: 630.0, sealing_d3_mm: 734.0, outer_d4_mm: 734.0, thickness_mm: 3.0 },
    // ---- HG/T 20606-2009 表 4.0.2-2 非金属平垫片 RF 型 (PN40, DN15~DN400) ----
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 40, dn_mm: 15, inner_d1_mm: 22.0, sealing_d2_mm: 22.0, sealing_d3_mm: 51.0, outer_d4_mm: 51.0, thickness_mm: 1.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 40, dn_mm: 20, inner_d1_mm: 27.0, sealing_d2_mm: 27.0, sealing_d3_mm: 61.0, outer_d4_mm: 61.0, thickness_mm: 1.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 40, dn_mm: 25, inner_d1_mm: 34.0, sealing_d2_mm: 34.0, sealing_d3_mm: 71.0, outer_d4_mm: 71.0, thickness_mm: 1.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 40, dn_mm: 32, inner_d1_mm: 43.0, sealing_d2_mm: 43.0, sealing_d3_mm: 82.0, outer_d4_mm: 82.0, thickness_mm: 1.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 40, dn_mm: 40, inner_d1_mm: 49.0, sealing_d2_mm: 49.0, sealing_d3_mm: 92.0, outer_d4_mm: 92.0, thickness_mm: 1.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 40, dn_mm: 50, inner_d1_mm: 61.0, sealing_d2_mm: 61.0, sealing_d3_mm: 107.0, outer_d4_mm: 107.0, thickness_mm: 1.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 40, dn_mm: 65, inner_d1_mm: 77.0, sealing_d2_mm: 77.0, sealing_d3_mm: 127.0, outer_d4_mm: 127.0, thickness_mm: 1.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 40, dn_mm: 80, inner_d1_mm: 89.0, sealing_d2_mm: 89.0, sealing_d3_mm: 142.0, outer_d4_mm: 142.0, thickness_mm: 1.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 40, dn_mm: 100, inner_d1_mm: 115.0, sealing_d2_mm: 115.0, sealing_d3_mm: 168.0, outer_d4_mm: 168.0, thickness_mm: 1.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 40, dn_mm: 125, inner_d1_mm: 141.0, sealing_d2_mm: 141.0, sealing_d3_mm: 194.0, outer_d4_mm: 194.0, thickness_mm: 1.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 40, dn_mm: 150, inner_d1_mm: 169.0, sealing_d2_mm: 169.0, sealing_d3_mm: 224.0, outer_d4_mm: 224.0, thickness_mm: 1.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 40, dn_mm: 200, inner_d1_mm: 220.0, sealing_d2_mm: 220.0, sealing_d3_mm: 290.0, outer_d4_mm: 290.0, thickness_mm: 1.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 40, dn_mm: 250, inner_d1_mm: 273.0, sealing_d2_mm: 273.0, sealing_d3_mm: 352.0, outer_d4_mm: 352.0, thickness_mm: 1.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 40, dn_mm: 300, inner_d1_mm: 324.0, sealing_d2_mm: 324.0, sealing_d3_mm: 417.0, outer_d4_mm: 417.0, thickness_mm: 1.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 40, dn_mm: 350, inner_d1_mm: 377.0, sealing_d2_mm: 377.0, sealing_d3_mm: 474.0, outer_d4_mm: 474.0, thickness_mm: 3.0 },
    PipeFlangeGasketSpec { standard: "HG/T 20606-2009", gasket_kind: "NONMETAL_RF", pn_bar: 40, dn_mm: 400, inner_d1_mm: 426.0, sealing_d2_mm: 426.0, sealing_d3_mm: 546.0, outer_d4_mm: 546.0, thickness_mm: 3.0 },
    // ---- HG/T 20610-2009 表 4.0.1-1 金属缠绕垫片 D 型带内外环 (PN16, DN15~DN600, δ=4.5mm) ----
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 16, dn_mm: 15, inner_d1_mm: 22.0, sealing_d2_mm: 28.0, sealing_d3_mm: 38.0, outer_d4_mm: 51.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 16, dn_mm: 20, inner_d1_mm: 27.0, sealing_d2_mm: 33.0, sealing_d3_mm: 45.0, outer_d4_mm: 61.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 16, dn_mm: 25, inner_d1_mm: 34.0, sealing_d2_mm: 40.0, sealing_d3_mm: 52.0, outer_d4_mm: 71.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 16, dn_mm: 32, inner_d1_mm: 43.0, sealing_d2_mm: 49.0, sealing_d3_mm: 61.0, outer_d4_mm: 82.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 16, dn_mm: 40, inner_d1_mm: 49.0, sealing_d2_mm: 55.0, sealing_d3_mm: 67.0, outer_d4_mm: 92.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 16, dn_mm: 50, inner_d1_mm: 61.0, sealing_d2_mm: 70.0, sealing_d3_mm: 86.0, outer_d4_mm: 107.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 16, dn_mm: 65, inner_d1_mm: 77.0, sealing_d2_mm: 86.0, sealing_d3_mm: 102.0, outer_d4_mm: 127.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 16, dn_mm: 80, inner_d1_mm: 90.0, sealing_d2_mm: 99.0, sealing_d3_mm: 115.0, outer_d4_mm: 142.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 16, dn_mm: 100, inner_d1_mm: 116.0, sealing_d2_mm: 128.0, sealing_d3_mm: 144.0, outer_d4_mm: 162.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 16, dn_mm: 125, inner_d1_mm: 143.0, sealing_d2_mm: 155.0, sealing_d3_mm: 173.0, outer_d4_mm: 192.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 16, dn_mm: 150, inner_d1_mm: 170.0, sealing_d2_mm: 182.0, sealing_d3_mm: 200.0, outer_d4_mm: 218.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 16, dn_mm: 200, inner_d1_mm: 222.0, sealing_d2_mm: 234.0, sealing_d3_mm: 254.0, outer_d4_mm: 273.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 16, dn_mm: 250, inner_d1_mm: 276.0, sealing_d2_mm: 288.0, sealing_d3_mm: 310.0, outer_d4_mm: 329.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 16, dn_mm: 300, inner_d1_mm: 328.0, sealing_d2_mm: 340.0, sealing_d3_mm: 364.0, outer_d4_mm: 384.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 16, dn_mm: 350, inner_d1_mm: 381.0, sealing_d2_mm: 393.0, sealing_d3_mm: 417.0, outer_d4_mm: 444.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 16, dn_mm: 400, inner_d1_mm: 430.0, sealing_d2_mm: 442.0, sealing_d3_mm: 470.0, outer_d4_mm: 495.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 16, dn_mm: 450, inner_d1_mm: 471.0, sealing_d2_mm: 480.0, sealing_d3_mm: 506.0, outer_d4_mm: 555.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 16, dn_mm: 500, inner_d1_mm: 535.0, sealing_d2_mm: 547.0, sealing_d3_mm: 575.0, outer_d4_mm: 617.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 16, dn_mm: 600, inner_d1_mm: 636.0, sealing_d2_mm: 648.0, sealing_d3_mm: 676.0, outer_d4_mm: 734.0, thickness_mm: 4.5 },
    // ---- HG/T 20610-2009 表 4.0.1-1 金属缠绕垫片 D 型带内外环 (PN40, DN15~DN400, δ=4.5mm) ----
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 40, dn_mm: 15, inner_d1_mm: 22.0, sealing_d2_mm: 28.0, sealing_d3_mm: 38.0, outer_d4_mm: 51.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 40, dn_mm: 20, inner_d1_mm: 27.0, sealing_d2_mm: 33.0, sealing_d3_mm: 45.0, outer_d4_mm: 61.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 40, dn_mm: 25, inner_d1_mm: 34.0, sealing_d2_mm: 40.0, sealing_d3_mm: 52.0, outer_d4_mm: 71.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 40, dn_mm: 32, inner_d1_mm: 43.0, sealing_d2_mm: 49.0, sealing_d3_mm: 61.0, outer_d4_mm: 82.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 40, dn_mm: 40, inner_d1_mm: 49.0, sealing_d2_mm: 55.0, sealing_d3_mm: 67.0, outer_d4_mm: 92.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 40, dn_mm: 50, inner_d1_mm: 61.0, sealing_d2_mm: 70.0, sealing_d3_mm: 86.0, outer_d4_mm: 107.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 40, dn_mm: 65, inner_d1_mm: 77.0, sealing_d2_mm: 86.0, sealing_d3_mm: 102.0, outer_d4_mm: 127.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 40, dn_mm: 80, inner_d1_mm: 90.0, sealing_d2_mm: 99.0, sealing_d3_mm: 115.0, outer_d4_mm: 142.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 40, dn_mm: 100, inner_d1_mm: 116.0, sealing_d2_mm: 128.0, sealing_d3_mm: 144.0, outer_d4_mm: 168.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 40, dn_mm: 125, inner_d1_mm: 143.0, sealing_d2_mm: 155.0, sealing_d3_mm: 173.0, outer_d4_mm: 194.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 40, dn_mm: 150, inner_d1_mm: 170.0, sealing_d2_mm: 182.0, sealing_d3_mm: 200.0, outer_d4_mm: 224.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 40, dn_mm: 200, inner_d1_mm: 222.0, sealing_d2_mm: 234.0, sealing_d3_mm: 254.0, outer_d4_mm: 290.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 40, dn_mm: 250, inner_d1_mm: 276.0, sealing_d2_mm: 288.0, sealing_d3_mm: 310.0, outer_d4_mm: 352.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 40, dn_mm: 300, inner_d1_mm: 328.0, sealing_d2_mm: 340.0, sealing_d3_mm: 364.0, outer_d4_mm: 417.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 40, dn_mm: 350, inner_d1_mm: 381.0, sealing_d2_mm: 393.0, sealing_d3_mm: 417.0, outer_d4_mm: 474.0, thickness_mm: 4.5 },
    PipeFlangeGasketSpec { standard: "HG/T 20610-2009", gasket_kind: "SPIRAL_D", pn_bar: 40, dn_mm: 400, inner_d1_mm: 430.0, sealing_d2_mm: 442.0, sealing_d3_mm: 470.0, outer_d4_mm: 546.0, thickness_mm: 4.5 },
];

pub fn find_pipe_flange_gasket(
    gasket_kind: &str,
    dn_mm: u32,
    pn_bar: u32,
) -> Option<&'static PipeFlangeGasketSpec> {
    let k = gasket_kind.trim().to_ascii_uppercase();
    let target_kind = if k.contains("SPIRAL") || k.contains("20610") || k.contains("缠绕") {
        "SPIRAL_D"
    } else {
        "NONMETAL_RF"
    };
    let target_pn = if pn_bar <= 16 { 16 } else { 40 };
    PIPE_FLANGE_GASKET_SPECS
        .iter()
        .find(|r| r.gasket_kind == target_kind && r.pn_bar == target_pn && r.dn_mm == dn_mm)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fittings_and_blind_invariants() {
        assert_eq!(find_tee(100).unwrap().center_to_end_c_mm, 105.0);
        let t1200 = find_tee(1200).unwrap();
        assert_eq!(t1200.center_to_end_c_mm, 889.0);
        assert_eq!(t1200.branch_to_end_m_mm, 838.0);
        assert_eq!(find_reducer(200, 150).unwrap().length_h_mm, 152.0);
        let c150 = find_pipe_cap(150).unwrap();
        assert_eq!(c150.length_e_mm, 89.0);
        assert_eq!(c150.limit_thickness_mm, 10.92);
        assert_eq!(c150.thick_length_e1_mm, 102.0);
        let sb = find_spectacle_blind(150, 16).unwrap();
        assert!(sb.inner_d_mm < sb.outer_d_mm && sb.outer_d_mm < sb.center_dist_a_mm);
        assert_eq!(sb.unit_weight_kg, 5.36);

        let g350 = find_pipe_flange_gasket("SPIRAL_D", 350, 16).unwrap();
        assert_eq!((g350.inner_d1_mm, g350.sealing_d2_mm, g350.sealing_d3_mm), (381.0, 393.0, 417.0));
        let g450 = find_pipe_flange_gasket("SPIRAL_D", 450, 16).unwrap();
        assert_eq!((g450.inner_d1_mm, g450.sealing_d2_mm, g450.sealing_d3_mm), (471.0, 480.0, 506.0));
        let g600 = find_pipe_flange_gasket("SPIRAL_D", 600, 16).unwrap();
        assert_eq!((g600.inner_d1_mm, g600.sealing_d2_mm, g600.sealing_d3_mm), (636.0, 648.0, 676.0));
        let rf350 = find_pipe_flange_gasket("NONMETAL_RF", 350, 16).unwrap();
        assert_eq!((rf350.inner_d1_mm, rf350.thickness_mm), (377.0, 3.0));
        let rf150 = find_pipe_flange_gasket("NONMETAL_RF", 150, 16).unwrap();
        assert_eq!(rf150.thickness_mm, 1.5);

        for g in PIPE_FLANGE_GASKET_SPECS {
            assert!(g.inner_d1_mm <= g.sealing_d2_mm);
            assert!(g.sealing_d2_mm < g.sealing_d3_mm);
            assert!(g.sealing_d3_mm <= g.outer_d4_mm);
        }
    }
}
