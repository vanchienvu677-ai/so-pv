//! 常用热轧型钢截面尺寸与理论米重标准表（GB/T 706-2026 / GB/T 11263-2024）。
//!
//! 覆盖压力容器及非标化工设备高频结构件：
//! - 热轧槽钢（GB/T 706-2026，2026-12-01 实施，代替 2016 版）：`[5` ~ `[32a`（矩形槽加劲、搅拌机座梁、平台主次梁）
//! - 热轧工字钢（GB/T 706-2026）：`I10` ~ `I32b`（跨槽主梁、高架底架）
//! - 热轧等边角钢（GB/T 706-2026）：`L40×4` ~ `L140×12`（筒体加强圈、包边、爬梯护栏；大规格截面积已按原表 `r1 = d/3` 校准）
//! - 热轧 H 型钢（GB/T 11263-2024，2025-05-01 实施，代替 2017 版）：`HW` / `HM` / `HN`（高架立柱、设备框架主梁）

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct StructuralSteelSpec {
    /// 型钢类别："CHANNEL"(槽钢) / "IBEAM"(工字钢) / "ANGLE"(等边角钢) / "HBEAM"(H型钢)
    pub category: &'static str,
    /// 标准型号（如 "[10"、"I20a"、"L100x10"、"HW200x200"）
    pub designation: &'static str,
    /// 执行标准
    pub standard: &'static str,
    /// 截面高度 h（角钢为边宽 b，mm）
    pub height_h_mm: f64,
    /// 腿宽 / 翼缘宽 b（角钢为边宽 b，mm）
    pub width_b_mm: f64,
    /// 腰厚 / 腹板厚 d（角钢为边厚 d，mm）
    pub web_thk_d_mm: f64,
    /// 平均腿厚 / 翼缘厚 t（角钢同边厚 d，mm）
    pub flange_thk_t_mm: f64,
    /// 理论截面积 A（cm²）
    pub area_cm2: f64,
    /// 理论米重（kg/m，按钢材密度 7.85 g/cm³）
    pub weight_kg_per_m: f64,
}

/// 国标常用热轧型钢主表（70 档高频规格）。
pub const STRUCTURAL_STEEL_TABLE: &[StructuralSteelSpec] = &[
    // ── 一、热轧槽钢（GB/T 706-2026，原表 A.2 校准）──
    StructuralSteelSpec { category: "CHANNEL", designation: "[5", standard: "GB/T 706-2026", height_h_mm: 50.0, width_b_mm: 37.0, web_thk_d_mm: 4.5, flange_thk_t_mm: 7.0, area_cm2: 6.925, weight_kg_per_m: 5.44 },
    StructuralSteelSpec { category: "CHANNEL", designation: "[6.3", standard: "GB/T 706-2026", height_h_mm: 63.0, width_b_mm: 40.0, web_thk_d_mm: 4.8, flange_thk_t_mm: 7.5, area_cm2: 8.446, weight_kg_per_m: 6.63 },
    StructuralSteelSpec { category: "CHANNEL", designation: "[8", standard: "GB/T 706-2026", height_h_mm: 80.0, width_b_mm: 43.0, web_thk_d_mm: 5.0, flange_thk_t_mm: 8.0, area_cm2: 10.24, weight_kg_per_m: 8.04 },
    StructuralSteelSpec { category: "CHANNEL", designation: "[10", standard: "GB/T 706-2026", height_h_mm: 100.0, width_b_mm: 48.0, web_thk_d_mm: 5.3, flange_thk_t_mm: 8.5, area_cm2: 12.74, weight_kg_per_m: 10.0 },
    StructuralSteelSpec { category: "CHANNEL", designation: "[12.6", standard: "GB/T 706-2026", height_h_mm: 126.0, width_b_mm: 53.0, web_thk_d_mm: 5.5, flange_thk_t_mm: 9.0, area_cm2: 15.69, weight_kg_per_m: 12.3 },
    StructuralSteelSpec { category: "CHANNEL", designation: "[14a", standard: "GB/T 706-2026", height_h_mm: 140.0, width_b_mm: 58.0, web_thk_d_mm: 6.0, flange_thk_t_mm: 9.5, area_cm2: 18.51, weight_kg_per_m: 14.5 },
    StructuralSteelSpec { category: "CHANNEL", designation: "[14b", standard: "GB/T 706-2026", height_h_mm: 140.0, width_b_mm: 60.0, web_thk_d_mm: 8.0, flange_thk_t_mm: 9.5, area_cm2: 21.31, weight_kg_per_m: 16.7 },
    StructuralSteelSpec { category: "CHANNEL", designation: "[16a", standard: "GB/T 706-2026", height_h_mm: 160.0, width_b_mm: 63.0, web_thk_d_mm: 6.5, flange_thk_t_mm: 10.0, area_cm2: 21.95, weight_kg_per_m: 17.2 },
    StructuralSteelSpec { category: "CHANNEL", designation: "[16b", standard: "GB/T 706-2026", height_h_mm: 160.0, width_b_mm: 65.0, web_thk_d_mm: 8.5, flange_thk_t_mm: 10.0, area_cm2: 25.15, weight_kg_per_m: 19.8 },
    StructuralSteelSpec { category: "CHANNEL", designation: "[18a", standard: "GB/T 706-2026", height_h_mm: 180.0, width_b_mm: 68.0, web_thk_d_mm: 7.0, flange_thk_t_mm: 10.5, area_cm2: 25.69, weight_kg_per_m: 20.2 },
    StructuralSteelSpec { category: "CHANNEL", designation: "[18b", standard: "GB/T 706-2026", height_h_mm: 180.0, width_b_mm: 70.0, web_thk_d_mm: 9.0, flange_thk_t_mm: 10.5, area_cm2: 29.29, weight_kg_per_m: 23.0 },
    StructuralSteelSpec { category: "CHANNEL", designation: "[20a", standard: "GB/T 706-2026", height_h_mm: 200.0, width_b_mm: 73.0, web_thk_d_mm: 7.0, flange_thk_t_mm: 11.0, area_cm2: 28.83, weight_kg_per_m: 22.6 },
    StructuralSteelSpec { category: "CHANNEL", designation: "[20b", standard: "GB/T 706-2026", height_h_mm: 200.0, width_b_mm: 75.0, web_thk_d_mm: 9.0, flange_thk_t_mm: 11.0, area_cm2: 32.83, weight_kg_per_m: 25.8 },
    StructuralSteelSpec { category: "CHANNEL", designation: "[22a", standard: "GB/T 706-2026", height_h_mm: 220.0, width_b_mm: 77.0, web_thk_d_mm: 7.0, flange_thk_t_mm: 11.5, area_cm2: 31.83, weight_kg_per_m: 25.0 },
    StructuralSteelSpec { category: "CHANNEL", designation: "[22b", standard: "GB/T 706-2026", height_h_mm: 220.0, width_b_mm: 79.0, web_thk_d_mm: 9.0, flange_thk_t_mm: 11.5, area_cm2: 36.23, weight_kg_per_m: 28.5 },
    StructuralSteelSpec { category: "CHANNEL", designation: "[25a", standard: "GB/T 706-2026", height_h_mm: 250.0, width_b_mm: 78.0, web_thk_d_mm: 7.0, flange_thk_t_mm: 12.0, area_cm2: 34.91, weight_kg_per_m: 27.4 },
    StructuralSteelSpec { category: "CHANNEL", designation: "[25b", standard: "GB/T 706-2026", height_h_mm: 250.0, width_b_mm: 80.0, web_thk_d_mm: 9.0, flange_thk_t_mm: 12.0, area_cm2: 39.91, weight_kg_per_m: 31.3 },
    StructuralSteelSpec { category: "CHANNEL", designation: "[28a", standard: "GB/T 706-2026", height_h_mm: 280.0, width_b_mm: 82.0, web_thk_d_mm: 7.5, flange_thk_t_mm: 12.5, area_cm2: 40.02, weight_kg_per_m: 31.4 },
    StructuralSteelSpec { category: "CHANNEL", designation: "[28b", standard: "GB/T 706-2026", height_h_mm: 280.0, width_b_mm: 84.0, web_thk_d_mm: 9.5, flange_thk_t_mm: 12.5, area_cm2: 45.62, weight_kg_per_m: 35.8 },
    StructuralSteelSpec { category: "CHANNEL", designation: "[30a", standard: "GB/T 706-2026", height_h_mm: 300.0, width_b_mm: 85.0, web_thk_d_mm: 7.5, flange_thk_t_mm: 13.5, area_cm2: 43.89, weight_kg_per_m: 34.5 },
    StructuralSteelSpec { category: "CHANNEL", designation: "[32a", standard: "GB/T 706-2026", height_h_mm: 320.0, width_b_mm: 88.0, web_thk_d_mm: 8.0, flange_thk_t_mm: 14.0, area_cm2: 48.50, weight_kg_per_m: 38.1 },

    // ── 二、热轧工字钢（GB/T 706-2026，原表 A.1 校准）──
    StructuralSteelSpec { category: "IBEAM", designation: "I10", standard: "GB/T 706-2026", height_h_mm: 100.0, width_b_mm: 68.0, web_thk_d_mm: 4.5, flange_thk_t_mm: 7.6, area_cm2: 14.33, weight_kg_per_m: 11.3 },
    StructuralSteelSpec { category: "IBEAM", designation: "I12.6", standard: "GB/T 706-2026", height_h_mm: 126.0, width_b_mm: 74.0, web_thk_d_mm: 5.0, flange_thk_t_mm: 8.4, area_cm2: 18.10, weight_kg_per_m: 14.2 },
    StructuralSteelSpec { category: "IBEAM", designation: "I14", standard: "GB/T 706-2026", height_h_mm: 140.0, width_b_mm: 80.0, web_thk_d_mm: 5.5, flange_thk_t_mm: 9.1, area_cm2: 21.50, weight_kg_per_m: 16.9 },
    StructuralSteelSpec { category: "IBEAM", designation: "I16", standard: "GB/T 706-2026", height_h_mm: 160.0, width_b_mm: 88.0, web_thk_d_mm: 6.0, flange_thk_t_mm: 9.9, area_cm2: 26.11, weight_kg_per_m: 20.5 },
    StructuralSteelSpec { category: "IBEAM", designation: "I18", standard: "GB/T 706-2026", height_h_mm: 180.0, width_b_mm: 94.0, web_thk_d_mm: 6.5, flange_thk_t_mm: 10.7, area_cm2: 30.74, weight_kg_per_m: 24.1 },
    StructuralSteelSpec { category: "IBEAM", designation: "I20a", standard: "GB/T 706-2026", height_h_mm: 200.0, width_b_mm: 100.0, web_thk_d_mm: 7.0, flange_thk_t_mm: 11.4, area_cm2: 35.55, weight_kg_per_m: 27.9 },
    StructuralSteelSpec { category: "IBEAM", designation: "I20b", standard: "GB/T 706-2026", height_h_mm: 200.0, width_b_mm: 102.0, web_thk_d_mm: 9.0, flange_thk_t_mm: 11.4, area_cm2: 39.55, weight_kg_per_m: 31.1 },
    StructuralSteelSpec { category: "IBEAM", designation: "I22a", standard: "GB/T 706-2026", height_h_mm: 220.0, width_b_mm: 110.0, web_thk_d_mm: 7.5, flange_thk_t_mm: 12.3, area_cm2: 42.10, weight_kg_per_m: 33.1 },
    StructuralSteelSpec { category: "IBEAM", designation: "I22b", standard: "GB/T 706-2026", height_h_mm: 220.0, width_b_mm: 112.0, web_thk_d_mm: 9.5, flange_thk_t_mm: 12.3, area_cm2: 46.50, weight_kg_per_m: 36.5 },
    StructuralSteelSpec { category: "IBEAM", designation: "I25a", standard: "GB/T 706-2026", height_h_mm: 250.0, width_b_mm: 116.0, web_thk_d_mm: 8.0, flange_thk_t_mm: 13.0, area_cm2: 48.51, weight_kg_per_m: 38.1 },
    StructuralSteelSpec { category: "IBEAM", designation: "I25b", standard: "GB/T 706-2026", height_h_mm: 250.0, width_b_mm: 118.0, web_thk_d_mm: 10.0, flange_thk_t_mm: 13.0, area_cm2: 53.51, weight_kg_per_m: 42.0 },
    StructuralSteelSpec { category: "IBEAM", designation: "I28a", standard: "GB/T 706-2026", height_h_mm: 280.0, width_b_mm: 122.0, web_thk_d_mm: 8.5, flange_thk_t_mm: 13.7, area_cm2: 55.37, weight_kg_per_m: 43.5 },
    StructuralSteelSpec { category: "IBEAM", designation: "I28b", standard: "GB/T 706-2026", height_h_mm: 280.0, width_b_mm: 124.0, web_thk_d_mm: 10.5, flange_thk_t_mm: 13.7, area_cm2: 60.97, weight_kg_per_m: 47.9 },
    StructuralSteelSpec { category: "IBEAM", designation: "I32a", standard: "GB/T 706-2026", height_h_mm: 320.0, width_b_mm: 130.0, web_thk_d_mm: 9.5, flange_thk_t_mm: 15.0, area_cm2: 67.12, weight_kg_per_m: 52.7 },
    StructuralSteelSpec { category: "IBEAM", designation: "I32b", standard: "GB/T 706-2026", height_h_mm: 320.0, width_b_mm: 132.0, web_thk_d_mm: 11.5, flange_thk_t_mm: 15.0, area_cm2: 73.52, weight_kg_per_m: 57.7 },

    // ── 三、热轧等边角钢（GB/T 706-2026，原表 A.3 校准）──
    StructuralSteelSpec { category: "ANGLE", designation: "L40x4", standard: "GB/T 706-2026", height_h_mm: 40.0, width_b_mm: 40.0, web_thk_d_mm: 4.0, flange_thk_t_mm: 4.0, area_cm2: 3.086, weight_kg_per_m: 2.42 },
    StructuralSteelSpec { category: "ANGLE", designation: "L40x5", standard: "GB/T 706-2026", height_h_mm: 40.0, width_b_mm: 40.0, web_thk_d_mm: 5.0, flange_thk_t_mm: 5.0, area_cm2: 3.792, weight_kg_per_m: 2.98 },
    StructuralSteelSpec { category: "ANGLE", designation: "L50x5", standard: "GB/T 706-2026", height_h_mm: 50.0, width_b_mm: 50.0, web_thk_d_mm: 5.0, flange_thk_t_mm: 5.0, area_cm2: 4.803, weight_kg_per_m: 3.77 },
    StructuralSteelSpec { category: "ANGLE", designation: "L50x6", standard: "GB/T 706-2026", height_h_mm: 50.0, width_b_mm: 50.0, web_thk_d_mm: 6.0, flange_thk_t_mm: 6.0, area_cm2: 5.688, weight_kg_per_m: 4.46 },
    StructuralSteelSpec { category: "ANGLE", designation: "L63x5", standard: "GB/T 706-2026", height_h_mm: 63.0, width_b_mm: 63.0, web_thk_d_mm: 5.0, flange_thk_t_mm: 5.0, area_cm2: 6.143, weight_kg_per_m: 4.82 },
    StructuralSteelSpec { category: "ANGLE", designation: "L63x6", standard: "GB/T 706-2026", height_h_mm: 63.0, width_b_mm: 63.0, web_thk_d_mm: 6.0, flange_thk_t_mm: 6.0, area_cm2: 7.288, weight_kg_per_m: 5.72 },
    StructuralSteelSpec { category: "ANGLE", designation: "L75x6", standard: "GB/T 706-2026", height_h_mm: 75.0, width_b_mm: 75.0, web_thk_d_mm: 6.0, flange_thk_t_mm: 6.0, area_cm2: 8.797, weight_kg_per_m: 6.91 },
    StructuralSteelSpec { category: "ANGLE", designation: "L75x8", standard: "GB/T 706-2026", height_h_mm: 75.0, width_b_mm: 75.0, web_thk_d_mm: 8.0, flange_thk_t_mm: 8.0, area_cm2: 11.50, weight_kg_per_m: 9.03 },
    StructuralSteelSpec { category: "ANGLE", designation: "L80x6", standard: "GB/T 706-2026", height_h_mm: 80.0, width_b_mm: 80.0, web_thk_d_mm: 6.0, flange_thk_t_mm: 6.0, area_cm2: 9.397, weight_kg_per_m: 7.38 },
    StructuralSteelSpec { category: "ANGLE", designation: "L80x8", standard: "GB/T 706-2026", height_h_mm: 80.0, width_b_mm: 80.0, web_thk_d_mm: 8.0, flange_thk_t_mm: 8.0, area_cm2: 12.30, weight_kg_per_m: 9.66 },
    StructuralSteelSpec { category: "ANGLE", designation: "L90x8", standard: "GB/T 706-2026", height_h_mm: 90.0, width_b_mm: 90.0, web_thk_d_mm: 8.0, flange_thk_t_mm: 8.0, area_cm2: 13.94, weight_kg_per_m: 10.9 },
    StructuralSteelSpec { category: "ANGLE", designation: "L90x10", standard: "GB/T 706-2026", height_h_mm: 90.0, width_b_mm: 90.0, web_thk_d_mm: 10.0, flange_thk_t_mm: 10.0, area_cm2: 17.17, weight_kg_per_m: 13.5 },
    StructuralSteelSpec { category: "ANGLE", designation: "L100x8", standard: "GB/T 706-2026", height_h_mm: 100.0, width_b_mm: 100.0, web_thk_d_mm: 8.0, flange_thk_t_mm: 8.0, area_cm2: 15.64, weight_kg_per_m: 12.3 },
    StructuralSteelSpec { category: "ANGLE", designation: "L100x10", standard: "GB/T 706-2026", height_h_mm: 100.0, width_b_mm: 100.0, web_thk_d_mm: 10.0, flange_thk_t_mm: 10.0, area_cm2: 19.26, weight_kg_per_m: 15.1 },
    StructuralSteelSpec { category: "ANGLE", designation: "L100x12", standard: "GB/T 706-2026", height_h_mm: 100.0, width_b_mm: 100.0, web_thk_d_mm: 12.0, flange_thk_t_mm: 12.0, area_cm2: 22.80, weight_kg_per_m: 17.9 },
    StructuralSteelSpec { category: "ANGLE", designation: "L125x10", standard: "GB/T 706-2026", height_h_mm: 125.0, width_b_mm: 125.0, web_thk_d_mm: 10.0, flange_thk_t_mm: 10.0, area_cm2: 24.37, weight_kg_per_m: 19.1 },
    StructuralSteelSpec { category: "ANGLE", designation: "L125x12", standard: "GB/T 706-2026", height_h_mm: 125.0, width_b_mm: 125.0, web_thk_d_mm: 12.0, flange_thk_t_mm: 12.0, area_cm2: 28.91, weight_kg_per_m: 22.7 },
    StructuralSteelSpec { category: "ANGLE", designation: "L140x12", standard: "GB/T 706-2026", height_h_mm: 140.0, width_b_mm: 140.0, web_thk_d_mm: 12.0, flange_thk_t_mm: 12.0, area_cm2: 32.51, weight_kg_per_m: 25.5 },

    // ── 四、热轧 H 型钢（GB/T 11263-2024：HW 宽翼缘 / HM 中翼缘 / HN 窄翼缘）──
    StructuralSteelSpec { category: "HBEAM", designation: "HW100x100", standard: "GB/T 11263-2024", height_h_mm: 100.0, width_b_mm: 100.0, web_thk_d_mm: 6.0, flange_thk_t_mm: 8.0, area_cm2: 21.58, weight_kg_per_m: 16.9 },
    StructuralSteelSpec { category: "HBEAM", designation: "HW125x125", standard: "GB/T 11263-2024", height_h_mm: 125.0, width_b_mm: 125.0, web_thk_d_mm: 6.5, flange_thk_t_mm: 9.0, area_cm2: 30.00, weight_kg_per_m: 23.6 },
    StructuralSteelSpec { category: "HBEAM", designation: "HW150x150", standard: "GB/T 11263-2024", height_h_mm: 150.0, width_b_mm: 150.0, web_thk_d_mm: 7.0, flange_thk_t_mm: 10.0, area_cm2: 39.64, weight_kg_per_m: 31.1 },
    StructuralSteelSpec { category: "HBEAM", designation: "HW175x175", standard: "GB/T 11263-2024", height_h_mm: 175.0, width_b_mm: 175.0, web_thk_d_mm: 7.5, flange_thk_t_mm: 11.0, area_cm2: 51.42, weight_kg_per_m: 40.4 },
    StructuralSteelSpec { category: "HBEAM", designation: "HW200x200", standard: "GB/T 11263-2024", height_h_mm: 200.0, width_b_mm: 200.0, web_thk_d_mm: 8.0, flange_thk_t_mm: 12.0, area_cm2: 63.53, weight_kg_per_m: 49.9 },
    StructuralSteelSpec { category: "HBEAM", designation: "HW250x250", standard: "GB/T 11263-2024", height_h_mm: 250.0, width_b_mm: 250.0, web_thk_d_mm: 9.0, flange_thk_t_mm: 14.0, area_cm2: 91.43, weight_kg_per_m: 71.8 },
    StructuralSteelSpec { category: "HBEAM", designation: "HW300x300", standard: "GB/T 11263-2024", height_h_mm: 300.0, width_b_mm: 300.0, web_thk_d_mm: 10.0, flange_thk_t_mm: 15.0, area_cm2: 118.5, weight_kg_per_m: 93.0 },
    StructuralSteelSpec { category: "HBEAM", designation: "HM150x100", standard: "GB/T 11263-2024", height_h_mm: 148.0, width_b_mm: 100.0, web_thk_d_mm: 6.0, flange_thk_t_mm: 9.0, area_cm2: 26.34, weight_kg_per_m: 20.7 },
    StructuralSteelSpec { category: "HBEAM", designation: "HM200x150", standard: "GB/T 11263-2024", height_h_mm: 194.0, width_b_mm: 150.0, web_thk_d_mm: 6.0, flange_thk_t_mm: 9.0, area_cm2: 38.10, weight_kg_per_m: 29.9 },
    StructuralSteelSpec { category: "HBEAM", designation: "HM250x175", standard: "GB/T 11263-2024", height_h_mm: 244.0, width_b_mm: 175.0, web_thk_d_mm: 7.0, flange_thk_t_mm: 11.0, area_cm2: 55.49, weight_kg_per_m: 43.6 },
    StructuralSteelSpec { category: "HBEAM", designation: "HM300x200", standard: "GB/T 11263-2024", height_h_mm: 294.0, width_b_mm: 200.0, web_thk_d_mm: 8.0, flange_thk_t_mm: 12.0, area_cm2: 71.05, weight_kg_per_m: 55.8 },
    StructuralSteelSpec { category: "HBEAM", designation: "HN150x75", standard: "GB/T 11263-2024", height_h_mm: 150.0, width_b_mm: 75.0, web_thk_d_mm: 5.0, flange_thk_t_mm: 7.0, area_cm2: 17.84, weight_kg_per_m: 14.0 },
    StructuralSteelSpec { category: "HBEAM", designation: "HN200x100", standard: "GB/T 11263-2024", height_h_mm: 200.0, width_b_mm: 100.0, web_thk_d_mm: 5.5, flange_thk_t_mm: 8.0, area_cm2: 26.66, weight_kg_per_m: 20.9 },
    StructuralSteelSpec { category: "HBEAM", designation: "HN250x125", standard: "GB/T 11263-2024", height_h_mm: 250.0, width_b_mm: 125.0, web_thk_d_mm: 6.0, flange_thk_t_mm: 9.0, area_cm2: 36.95, weight_kg_per_m: 29.0 },
    StructuralSteelSpec { category: "HBEAM", designation: "HN300x150", standard: "GB/T 11263-2024", height_h_mm: 300.0, width_b_mm: 150.0, web_thk_d_mm: 6.5, flange_thk_t_mm: 9.0, area_cm2: 46.78, weight_kg_per_m: 36.7 },
    StructuralSteelSpec { category: "HBEAM", designation: "HN400x200", standard: "GB/T 11263-2024", height_h_mm: 400.0, width_b_mm: 200.0, web_thk_d_mm: 8.0, flange_thk_t_mm: 13.0, area_cm2: 83.37, weight_kg_per_m: 65.4 },
];

/// 按型号查询常用热轧型钢（兼容 `×`/`*`/`x`、`∠`/`L`、`C`/`[` 及大小写）。
pub fn find_structural_steel(designation: &str) -> Option<StructuralSteelSpec> {
    let norm = designation
        .trim()
        .replace(' ', "")
        .replace(['×', '*'], "x")
        .replace('∠', "L")
        .to_ascii_uppercase();
    // 允许用 "C10" / "10#" 查询 "[10"
    let norm_alt = if let Some(rest) = norm.strip_prefix('C') {
        format!("[{rest}")
    } else if let Some(rest) = norm.strip_suffix('#') {
        format!("[{rest}")
    } else {
        norm.clone()
    };

    STRUCTURAL_STEEL_TABLE
        .iter()
        .find(|r| {
            let d = r.designation.to_ascii_uppercase();
            d == norm || d == norm_alt
        })
        .copied()
}

/// 按类别列出常用热轧型钢（`CHANNEL` / `IBEAM` / `ANGLE` / `HBEAM`）。
pub fn list_structural_steel_by_category(category: &str) -> Vec<StructuralSteelSpec> {
    let cat = category.trim().to_ascii_uppercase();
    STRUCTURAL_STEEL_TABLE
        .iter()
        .filter(|r| r.category == cat)
        .copied()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn structural_steel_lookup_and_physics_check() {
        let ch10 = find_structural_steel("[10").unwrap();
        assert_eq!(ch10.height_h_mm, 100.0);
        assert!((ch10.weight_kg_per_m - 10.0).abs() < 0.05);

        // 兼容常见写法
        assert_eq!(find_structural_steel("10#").unwrap().designation, "[10");
        assert_eq!(find_structural_steel("∠100×10").unwrap().designation, "L100x10");
        assert_eq!(find_structural_steel("hw200*200").unwrap().designation, "HW200x200");
        assert!((find_structural_steel("I20a").unwrap().weight_kg_per_m - 27.9).abs() < 0.05);
        assert!(!list_structural_steel_by_category("CHANNEL").is_empty());
        assert!(!list_structural_steel_by_category("HBEAM").is_empty());

        // 物理一致性：每条记录 weight_kg_per_m ≈ area_cm2 * 0.785（误差 < 1.5%）
        for r in STRUCTURAL_STEEL_TABLE {
            let calc = r.area_cm2 * 0.785;
            let rel = (r.weight_kg_per_m - calc).abs() / calc;
            assert!(
                rel < 0.015,
                "型钢 {} 米重 {} 与截面积换算 {} 偏差 {:.2}%",
                r.designation,
                r.weight_kg_per_m,
                calc,
                rel * 100.0
            );
        }
    }
}
