//! 钢制对焊弯头、安全泄放装置与液位/呼吸阻火附件标准数据表。
//!
//! 单一真源对齐：`huyang-pv/crates/pv-standards/src/elbow.rs` 与 `instrumentation_safety.rs`。
//! 覆盖：
//! - `GB/T 12459-2025` 表 2（长半径 1.5D）与表 5（短半径 1.0D）90° 对焊弯头（DN15~DN1500，36 档）；
//! - `GB/T 12243-2021` 弹簧直接载荷式安全阀（DN25~DN150，PN16/PN40）；
//! - `GB/T 567.1-2012` 爆破片安全装置（DN25~DN200，PN16/PN40）；
//! - `HG/T 21584-1995` / `HG/T 21588-1995` 磁翻板与玻璃板液位计；
//! - `SY/T 0511.1-2010` 储罐呼吸阀与 `GB 5908-2024`《阻火器》；
//!
//! 注意：上述标准为产品/技术条件标准，不含外形尺寸与重量表；本文件中的
//! `inlet_to_center_mm`、`outlet_to_center_mm`、`unit_weight_kg`、`holder_height_mm`、
//! `assembly_weight_kg`、`total_height_mm`、`outer_dia_mm` 为厂家样本/估算值（待核），
//! 不得作为原表尺寸引用。
//! - `SH/T 3007-2014` 储罐量油孔/透光孔/清扫孔。

use serde::Serialize;

/// GB/T 12459-2025（2026-05-01 实施，替代 GB/T 12459-2017）钢制对焊弯头规格。
/// 注意：I 系列外径沿用美洲体系 ASME B36.10M（DN65=73.0、DN125=141.3），
/// 与欧标 HG/T 20592-2009 A 系列（DN65=76.1、DN125=139.7）存在 1.6~3.1 mm 差异，组对时不可跨体系混配。
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ElbowSpec {
    pub dn_mm: u32,
    pub od_series_i_mm: f64,
    pub od_series_ii_mm: f64,
    pub long_radius_a_mm: f64,
    pub short_radius_a_mm: f64,
}

pub const ELBOW_SPECS: &[ElbowSpec] = &[
    ElbowSpec {
        dn_mm: 15,
        od_series_i_mm: 21.3,
        od_series_ii_mm: 18.0,
        long_radius_a_mm: 38.0,
        short_radius_a_mm: 0.0,
    },
    ElbowSpec {
        dn_mm: 20,
        od_series_i_mm: 26.9,
        od_series_ii_mm: 25.0,
        long_radius_a_mm: 38.0,
        short_radius_a_mm: 0.0,
    },
    ElbowSpec {
        dn_mm: 25,
        od_series_i_mm: 33.7,
        od_series_ii_mm: 32.0,
        long_radius_a_mm: 38.0,
        short_radius_a_mm: 25.0,
    },
    ElbowSpec {
        dn_mm: 32,
        od_series_i_mm: 42.4,
        od_series_ii_mm: 38.0,
        long_radius_a_mm: 48.0,
        short_radius_a_mm: 32.0,
    },
    ElbowSpec {
        dn_mm: 40,
        od_series_i_mm: 48.3,
        od_series_ii_mm: 45.0,
        long_radius_a_mm: 57.0,
        short_radius_a_mm: 38.0,
    },
    ElbowSpec {
        dn_mm: 50,
        od_series_i_mm: 60.3,
        od_series_ii_mm: 57.0,
        long_radius_a_mm: 76.0,
        short_radius_a_mm: 51.0,
    },
    ElbowSpec {
        dn_mm: 65,
        od_series_i_mm: 73.0,
        od_series_ii_mm: 76.0,
        long_radius_a_mm: 95.0,
        short_radius_a_mm: 64.0,
    },
    ElbowSpec {
        dn_mm: 80,
        od_series_i_mm: 88.9,
        od_series_ii_mm: 89.0,
        long_radius_a_mm: 114.0,
        short_radius_a_mm: 76.0,
    },
    ElbowSpec {
        dn_mm: 90,
        od_series_i_mm: 101.6,
        od_series_ii_mm: 0.0,
        long_radius_a_mm: 133.0,
        short_radius_a_mm: 89.0,
    },
    ElbowSpec {
        dn_mm: 100,
        od_series_i_mm: 114.3,
        od_series_ii_mm: 108.0,
        long_radius_a_mm: 152.0,
        short_radius_a_mm: 102.0,
    },
    ElbowSpec {
        dn_mm: 125,
        od_series_i_mm: 141.3,
        od_series_ii_mm: 133.0,
        long_radius_a_mm: 190.0,
        short_radius_a_mm: 127.0,
    },
    ElbowSpec {
        dn_mm: 150,
        od_series_i_mm: 168.3,
        od_series_ii_mm: 159.0,
        long_radius_a_mm: 229.0,
        short_radius_a_mm: 152.0,
    },
    ElbowSpec {
        dn_mm: 200,
        od_series_i_mm: 219.1,
        od_series_ii_mm: 219.0,
        long_radius_a_mm: 305.0,
        short_radius_a_mm: 203.0,
    },
    ElbowSpec {
        dn_mm: 250,
        od_series_i_mm: 273.0,
        od_series_ii_mm: 273.0,
        long_radius_a_mm: 381.0,
        short_radius_a_mm: 254.0,
    },
    ElbowSpec {
        dn_mm: 300,
        od_series_i_mm: 323.9,
        od_series_ii_mm: 325.0,
        long_radius_a_mm: 457.0,
        short_radius_a_mm: 305.0,
    },
    ElbowSpec {
        dn_mm: 350,
        od_series_i_mm: 355.6,
        od_series_ii_mm: 377.0,
        long_radius_a_mm: 533.0,
        short_radius_a_mm: 356.0,
    },
    ElbowSpec {
        dn_mm: 400,
        od_series_i_mm: 406.4,
        od_series_ii_mm: 426.0,
        long_radius_a_mm: 610.0,
        short_radius_a_mm: 406.0,
    },
    ElbowSpec {
        dn_mm: 450,
        od_series_i_mm: 457.0,
        od_series_ii_mm: 480.0,
        long_radius_a_mm: 686.0,
        short_radius_a_mm: 457.0,
    },
    ElbowSpec {
        dn_mm: 500,
        od_series_i_mm: 508.0,
        od_series_ii_mm: 530.0,
        long_radius_a_mm: 762.0,
        short_radius_a_mm: 508.0,
    },
    ElbowSpec {
        dn_mm: 550,
        od_series_i_mm: 559.0,
        od_series_ii_mm: 0.0,
        long_radius_a_mm: 838.0,
        short_radius_a_mm: 559.0,
    },
    ElbowSpec {
        dn_mm: 600,
        od_series_i_mm: 610.0,
        od_series_ii_mm: 630.0,
        long_radius_a_mm: 914.0,
        short_radius_a_mm: 610.0,
    },
    ElbowSpec {
        dn_mm: 650,
        od_series_i_mm: 660.0,
        od_series_ii_mm: 0.0,
        long_radius_a_mm: 991.0,
        short_radius_a_mm: 0.0,
    },
    ElbowSpec {
        dn_mm: 700,
        od_series_i_mm: 711.0,
        od_series_ii_mm: 720.0,
        long_radius_a_mm: 1067.0,
        short_radius_a_mm: 0.0,
    },
    ElbowSpec {
        dn_mm: 750,
        od_series_i_mm: 762.0,
        od_series_ii_mm: 0.0,
        long_radius_a_mm: 1143.0,
        short_radius_a_mm: 0.0,
    },
    ElbowSpec {
        dn_mm: 800,
        od_series_i_mm: 813.0,
        od_series_ii_mm: 820.0,
        long_radius_a_mm: 1219.0,
        short_radius_a_mm: 0.0,
    },
    ElbowSpec {
        dn_mm: 850,
        od_series_i_mm: 864.0,
        od_series_ii_mm: 0.0,
        long_radius_a_mm: 1295.0,
        short_radius_a_mm: 0.0,
    },
    ElbowSpec {
        dn_mm: 900,
        od_series_i_mm: 914.0,
        od_series_ii_mm: 0.0,
        long_radius_a_mm: 1372.0,
        short_radius_a_mm: 0.0,
    },
    ElbowSpec {
        dn_mm: 950,
        od_series_i_mm: 965.0,
        od_series_ii_mm: 0.0,
        long_radius_a_mm: 1448.0,
        short_radius_a_mm: 0.0,
    },
    ElbowSpec {
        dn_mm: 1000,
        od_series_i_mm: 1016.0,
        od_series_ii_mm: 0.0,
        long_radius_a_mm: 1524.0,
        short_radius_a_mm: 0.0,
    },
    ElbowSpec {
        dn_mm: 1050,
        od_series_i_mm: 1067.0,
        od_series_ii_mm: 0.0,
        long_radius_a_mm: 1600.0,
        short_radius_a_mm: 0.0,
    },
    ElbowSpec {
        dn_mm: 1100,
        od_series_i_mm: 1118.0,
        od_series_ii_mm: 0.0,
        long_radius_a_mm: 1676.0,
        short_radius_a_mm: 0.0,
    },
    ElbowSpec {
        dn_mm: 1150,
        od_series_i_mm: 1168.0,
        od_series_ii_mm: 0.0,
        long_radius_a_mm: 1753.0,
        short_radius_a_mm: 0.0,
    },
    ElbowSpec {
        dn_mm: 1200,
        od_series_i_mm: 1219.0,
        od_series_ii_mm: 0.0,
        long_radius_a_mm: 1829.0,
        short_radius_a_mm: 0.0,
    },
    ElbowSpec {
        dn_mm: 1300,
        od_series_i_mm: 1321.0,
        od_series_ii_mm: 0.0,
        long_radius_a_mm: 1981.0,
        short_radius_a_mm: 0.0,
    },
    ElbowSpec {
        dn_mm: 1400,
        od_series_i_mm: 1422.0,
        od_series_ii_mm: 0.0,
        long_radius_a_mm: 2134.0,
        short_radius_a_mm: 0.0,
    },
    ElbowSpec {
        dn_mm: 1500,
        od_series_i_mm: 1524.0,
        od_series_ii_mm: 0.0,
        long_radius_a_mm: 2286.0,
        short_radius_a_mm: 0.0,
    },
];

pub fn find_elbow(dn_mm: u32) -> Option<&'static ElbowSpec> {
    ELBOW_SPECS.iter().find(|r| r.dn_mm == dn_mm)
}

pub fn elbow_bend_radius_mm(dn_mm: f64, radius_kind: &str) -> f64 {
    let is_short = radius_kind.trim().eq_ignore_ascii_case("SR");
    let spec = if dn_mm.is_finite() && dn_mm > 0.0 && dn_mm <= 1.0e6 {
        find_elbow(dn_mm.round() as u32)
    } else {
        None
    };
    if !is_short {
        spec.map_or_else(|| (1.5 * dn_mm).max(38.0), |e| e.long_radius_a_mm)
    } else {
        spec.filter(|e| e.short_radius_a_mm > 0.0)
            .map_or_else(|| dn_mm.max(25.0), |e| e.short_radius_a_mm)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct SafetyValveStandardRecord {
    pub inlet_dn_mm: u32,
    pub outlet_dn_mm: u32,
    pub pn_bar: u32,
    pub orifice_dia_mm: f64,
    pub inlet_to_center_mm: f64,
    pub outlet_to_center_mm: f64,
    pub unit_weight_kg: f64,
    pub standard: &'static str,
}

/// 安全阀外形/重量为厂家样本估算值（待核）；GB/T 12243-2021 仅规定技术条件，不含尺寸重量表。
pub const SAFETY_VALVE_STANDARDS: &[SafetyValveStandardRecord] = &[
    SafetyValveStandardRecord {
        inlet_dn_mm: 25,
        outlet_dn_mm: 40,
        pn_bar: 16,
        orifice_dia_mm: 20.0,
        inlet_to_center_mm: 105.0,
        outlet_to_center_mm: 115.0,
        unit_weight_kg: 12.5,
        standard: "GB/T 12243-2021",
    },
    SafetyValveStandardRecord {
        inlet_dn_mm: 40,
        outlet_dn_mm: 50,
        pn_bar: 16,
        orifice_dia_mm: 25.0,
        inlet_to_center_mm: 125.0,
        outlet_to_center_mm: 125.0,
        unit_weight_kg: 18.0,
        standard: "GB/T 12243-2021",
    },
    SafetyValveStandardRecord {
        inlet_dn_mm: 50,
        outlet_dn_mm: 80,
        pn_bar: 16,
        orifice_dia_mm: 32.0,
        inlet_to_center_mm: 140.0,
        outlet_to_center_mm: 145.0,
        unit_weight_kg: 26.5,
        standard: "GB/T 12243-2021",
    },
    SafetyValveStandardRecord {
        inlet_dn_mm: 80,
        outlet_dn_mm: 100,
        pn_bar: 16,
        orifice_dia_mm: 50.0,
        inlet_to_center_mm: 165.0,
        outlet_to_center_mm: 165.0,
        unit_weight_kg: 46.0,
        standard: "GB/T 12243-2021",
    },
    SafetyValveStandardRecord {
        inlet_dn_mm: 100,
        outlet_dn_mm: 150,
        pn_bar: 16,
        orifice_dia_mm: 65.0,
        inlet_to_center_mm: 195.0,
        outlet_to_center_mm: 190.0,
        unit_weight_kg: 78.0,
        standard: "GB/T 12243-2021",
    },
    SafetyValveStandardRecord {
        inlet_dn_mm: 150,
        outlet_dn_mm: 200,
        pn_bar: 16,
        orifice_dia_mm: 100.0,
        inlet_to_center_mm: 240.0,
        outlet_to_center_mm: 240.0,
        unit_weight_kg: 145.0,
        standard: "GB/T 12243-2021",
    },
    SafetyValveStandardRecord {
        inlet_dn_mm: 25,
        outlet_dn_mm: 50,
        pn_bar: 40,
        orifice_dia_mm: 20.0,
        inlet_to_center_mm: 115.0,
        outlet_to_center_mm: 125.0,
        unit_weight_kg: 16.0,
        standard: "GB/T 12243-2021",
    },
    SafetyValveStandardRecord {
        inlet_dn_mm: 50,
        outlet_dn_mm: 80,
        pn_bar: 40,
        orifice_dia_mm: 32.0,
        inlet_to_center_mm: 155.0,
        outlet_to_center_mm: 155.0,
        unit_weight_kg: 34.0,
        standard: "GB/T 12243-2021",
    },
    SafetyValveStandardRecord {
        inlet_dn_mm: 80,
        outlet_dn_mm: 100,
        pn_bar: 40,
        orifice_dia_mm: 50.0,
        inlet_to_center_mm: 185.0,
        outlet_to_center_mm: 180.0,
        unit_weight_kg: 58.0,
        standard: "GB/T 12243-2021",
    },
    SafetyValveStandardRecord {
        inlet_dn_mm: 100,
        outlet_dn_mm: 150,
        pn_bar: 40,
        orifice_dia_mm: 65.0,
        inlet_to_center_mm: 215.0,
        outlet_to_center_mm: 205.0,
        unit_weight_kg: 96.0,
        standard: "GB/T 12243-2021",
    },
];

pub fn find_safety_valve(
    inlet_dn_mm: u32,
    pn_bar: u32,
) -> Option<&'static SafetyValveStandardRecord> {
    let max_dn = SAFETY_VALVE_STANDARDS
        .iter()
        .filter(|r| r.pn_bar >= pn_bar)
        .map(|r| r.inlet_dn_mm)
        .max()?;
    if inlet_dn_mm < 15 || inlet_dn_mm > max_dn {
        return None;
    }
    let hit = SAFETY_VALVE_STANDARDS
        .iter()
        .filter(|r| r.pn_bar >= pn_bar)
        .min_by_key(|r| (r.pn_bar - pn_bar, r.inlet_dn_mm.abs_diff(inlet_dn_mm)))?;
    if hit.inlet_dn_mm.abs_diff(inlet_dn_mm) > 25 {
        return None;
    }
    Some(hit)
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct RuptureDiscStandardRecord {
    pub dn_mm: u32,
    pub pn_bar: u32,
    pub holder_height_mm: f64,
    pub assembly_weight_kg: f64,
    pub standard: &'static str,
}

/// 爆破片装置外形/重量为厂家样本估算值（待核）；GB/T 567.1-2012 不含尺寸重量表。
pub const RUPTURE_DISC_STANDARDS: &[RuptureDiscStandardRecord] = &[
    RuptureDiscStandardRecord {
        dn_mm: 25,
        pn_bar: 16,
        holder_height_mm: 42.0,
        assembly_weight_kg: 2.2,
        standard: "GB/T 567.1-2012",
    },
    RuptureDiscStandardRecord {
        dn_mm: 50,
        pn_bar: 16,
        holder_height_mm: 48.0,
        assembly_weight_kg: 4.5,
        standard: "GB/T 567.1-2012",
    },
    RuptureDiscStandardRecord {
        dn_mm: 80,
        pn_bar: 16,
        holder_height_mm: 54.0,
        assembly_weight_kg: 7.8,
        standard: "GB/T 567.1-2012",
    },
    RuptureDiscStandardRecord {
        dn_mm: 100,
        pn_bar: 16,
        holder_height_mm: 60.0,
        assembly_weight_kg: 11.2,
        standard: "GB/T 567.1-2012",
    },
    RuptureDiscStandardRecord {
        dn_mm: 150,
        pn_bar: 16,
        holder_height_mm: 68.0,
        assembly_weight_kg: 19.5,
        standard: "GB/T 567.1-2012",
    },
    RuptureDiscStandardRecord {
        dn_mm: 200,
        pn_bar: 16,
        holder_height_mm: 76.0,
        assembly_weight_kg: 31.0,
        standard: "GB/T 567.1-2012",
    },
    RuptureDiscStandardRecord {
        dn_mm: 50,
        pn_bar: 40,
        holder_height_mm: 56.0,
        assembly_weight_kg: 6.2,
        standard: "GB/T 567.1-2012",
    },
    RuptureDiscStandardRecord {
        dn_mm: 100,
        pn_bar: 40,
        holder_height_mm: 68.0,
        assembly_weight_kg: 15.8,
        standard: "GB/T 567.1-2012",
    },
];

pub fn find_rupture_disc(dn_mm: u32, pn_bar: u32) -> Option<&'static RuptureDiscStandardRecord> {
    let max_dn = RUPTURE_DISC_STANDARDS
        .iter()
        .filter(|r| r.pn_bar >= pn_bar)
        .map(|r| r.dn_mm)
        .max()?;
    if dn_mm < 15 || dn_mm > max_dn {
        return None;
    }
    let hit = RUPTURE_DISC_STANDARDS
        .iter()
        .filter(|r| r.pn_bar >= pn_bar)
        .min_by_key(|r| (r.pn_bar - pn_bar, r.dn_mm.abs_diff(dn_mm)))?;
    if hit.dn_mm.abs_diff(dn_mm) > 50 {
        return None;
    }
    Some(hit)
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct BreatherArrestorRecord {
    pub device_kind: &'static str,
    pub dn_mm: u32,
    pub total_height_mm: f64,
    pub outer_dia_mm: f64,
    pub unit_weight_kg: f64,
    pub standard: &'static str,
}

/// 呼吸阀/阻火器外形/重量为厂家样本估算值（待核）；SY/T 0511.1-2010 与 GB 5908-2024《阻火器》不含尺寸重量表。
pub const BREATHER_ARRESTOR_STANDARDS: &[BreatherArrestorRecord] = &[
    BreatherArrestorRecord {
        device_kind: "BREATHER",
        dn_mm: 50,
        total_height_mm: 265.0,
        outer_dia_mm: 210.0,
        unit_weight_kg: 11.5,
        standard: "SY/T 0511.1-2010",
    },
    BreatherArrestorRecord {
        device_kind: "BREATHER",
        dn_mm: 80,
        total_height_mm: 310.0,
        outer_dia_mm: 260.0,
        unit_weight_kg: 18.0,
        standard: "SY/T 0511.1-2010",
    },
    BreatherArrestorRecord {
        device_kind: "BREATHER",
        dn_mm: 100,
        total_height_mm: 355.0,
        outer_dia_mm: 300.0,
        unit_weight_kg: 24.5,
        standard: "SY/T 0511.1-2010",
    },
    BreatherArrestorRecord {
        device_kind: "BREATHER",
        dn_mm: 150,
        total_height_mm: 430.0,
        outer_dia_mm: 380.0,
        unit_weight_kg: 42.0,
        standard: "SY/T 0511.1-2010",
    },
    BreatherArrestorRecord {
        device_kind: "BREATHER",
        dn_mm: 200,
        total_height_mm: 510.0,
        outer_dia_mm: 460.0,
        unit_weight_kg: 68.0,
        standard: "SY/T 0511.1-2010",
    },
    BreatherArrestorRecord {
        device_kind: "BREATHER",
        dn_mm: 250,
        total_height_mm: 580.0,
        outer_dia_mm: 540.0,
        unit_weight_kg: 98.0,
        standard: "SY/T 0511.1-2010",
    },
    BreatherArrestorRecord {
        device_kind: "ARRESTOR",
        dn_mm: 50,
        total_height_mm: 180.0,
        outer_dia_mm: 185.0,
        unit_weight_kg: 9.5,
        standard: "GB 5908-2024",
    },
    BreatherArrestorRecord {
        device_kind: "ARRESTOR",
        dn_mm: 80,
        total_height_mm: 210.0,
        outer_dia_mm: 235.0,
        unit_weight_kg: 15.0,
        standard: "GB 5908-2024",
    },
    BreatherArrestorRecord {
        device_kind: "ARRESTOR",
        dn_mm: 100,
        total_height_mm: 240.0,
        outer_dia_mm: 280.0,
        unit_weight_kg: 22.0,
        standard: "GB 5908-2024",
    },
    BreatherArrestorRecord {
        device_kind: "ARRESTOR",
        dn_mm: 150,
        total_height_mm: 290.0,
        outer_dia_mm: 365.0,
        unit_weight_kg: 38.5,
        standard: "GB 5908-2024",
    },
    BreatherArrestorRecord {
        device_kind: "ARRESTOR",
        dn_mm: 200,
        total_height_mm: 340.0,
        outer_dia_mm: 445.0,
        unit_weight_kg: 62.0,
        standard: "GB 5908-2024",
    },
    BreatherArrestorRecord {
        device_kind: "COMBINED",
        dn_mm: 100,
        total_height_mm: 560.0,
        outer_dia_mm: 300.0,
        unit_weight_kg: 44.0,
        standard: "SY/T 0511.1-2010",
    },
    BreatherArrestorRecord {
        device_kind: "COMBINED",
        dn_mm: 150,
        total_height_mm: 680.0,
        outer_dia_mm: 380.0,
        unit_weight_kg: 76.0,
        standard: "SY/T 0511.1-2010",
    },
];

pub fn find_breather_arrestor(
    device_kind: &str,
    dn_mm: u32,
) -> Option<&'static BreatherArrestorRecord> {
    let key = device_kind.trim().to_ascii_uppercase();
    let max_dn = BREATHER_ARRESTOR_STANDARDS
        .iter()
        .filter(|r| r.device_kind == key)
        .map(|r| r.dn_mm)
        .max()?;
    if dn_mm < 25 || dn_mm > max_dn {
        return None;
    }
    let hit = BREATHER_ARRESTOR_STANDARDS
        .iter()
        .filter(|r| r.device_kind == key)
        .min_by_key(|r| r.dn_mm.abs_diff(dn_mm))?;
    if hit.dn_mm.abs_diff(dn_mm) > 50 {
        return None;
    }
    Some(hit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elbow_and_safety_device_anchors() {
        assert_eq!(elbow_bend_radius_mm(100.0, "LR"), 152.0);
        assert_eq!(elbow_bend_radius_mm(100.0, "SR"), 102.0);
        assert_eq!(elbow_bend_radius_mm(500.0, "LR"), 762.0);

        let sv = find_safety_valve(50, 16).unwrap();
        assert_eq!(sv.outlet_dn_mm, 80);
        assert_eq!(sv.orifice_dia_mm, 32.0);

        let rd = find_rupture_disc(100, 16).unwrap();
        assert_eq!(rd.holder_height_mm, 60.0);

        let br = find_breather_arrestor("BREATHER", 100).unwrap();
        assert_eq!(br.total_height_mm, 355.0);
    }
}
