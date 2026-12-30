//! 封头与开孔补强圈标准（GB/T 25198-2023《压力容器封头》 / NB/T 11025-2022《补强圈》）。
//!
//! - 封头：提供 EHA（2:1 内径基准椭圆）、EHB（2:1 外径基准椭圆）、THA（标准碟形）、
//!   SDH（球冠形）、HHA（半球形）的推荐直边、内/外表面积（直接用于衬胶面积核算）、
//!   内水容积、近似展平下料直径与按壁厚/密度计算的理论单重。
//! - 补强圈：提供 NB/T 11025-2022 表 A.1 全 16 档标准尺寸（DN50~DN600），含内孔 D1、
//!   外径 D2、M10 检漏信号孔、环面面积与理论单重。

use serde::Serialize;
use std::f64::consts::PI;

/// GB/T 25198-2023 标准封头公称直径系列（DN300~DN5000，共 29 档）。
#[allow(dead_code)]
pub const HEAD_STANDARD_DNS_MM: &[f64] = &[
    300.0, 350.0, 400.0, 450.0, 500.0, 600.0, 700.0, 800.0, 900.0, 1000.0, 1100.0, 1200.0,
    1300.0, 1400.0, 1500.0, 1600.0, 1800.0, 2000.0, 2200.0, 2400.0, 2600.0, 2800.0, 3000.0,
    3200.0, 3400.0, 3600.0, 4000.0, 4500.0, 5000.0,
];

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct HeadStandardSpec {
    pub standard: &'static str,
    pub head_type: &'static str,
    pub dn_mm: f64,
    pub thickness_mm: f64,
    /// 曲面深度 hi（mm）
    pub hi_mm: f64,
    /// 推荐直边高度 h2（mm，GB/T 25198-2023 5.1.2）
    pub h2_mm: f64,
    /// 封头总高 H = hi + h2（mm）
    pub total_height_mm: f64,
    /// 封头内表面积（m²，可用于衬胶/防腐面积核算）
    pub inner_area_m2: f64,
    /// 封头外表面积（m²，可用于外涂装/保温面积核算）
    pub outer_area_m2: f64,
    /// 封头内水容积（m³）
    pub inner_volume_m3: f64,
    /// 近似展平下料直径 Db（mm）
    pub blank_dia_mm: f64,
    /// 按给定壁厚与材料密度计算的理论质量（kg）
    pub mass_kg: f64,
}

/// GB/T 25198-2023 5.1.2 封头推荐直边高度 h2（mm）：
/// - 球冠形（SDH）与半球形（HHA）默认无直边（0 mm）；
/// - 椭圆形（EHA/EHB）、碟形（THA/THB）等带直边封头：D ≤ 2000 → 25 mm；D > 2000 → 40 mm。
pub fn head_recommended_h2_mm(head_type: &str, diameter_mm: f64) -> f64 {
    match head_type.trim().to_ascii_uppercase().as_str() {
        "SDH" | "HHA" | "SPHERICAL" => 0.0,
        _ => {
            if diameter_mm <= 2000.0 {
                25.0
            } else {
                40.0
            }
        }
    }
}

/// GB/T 25198-2023 封头几何尺寸、内/外表面积、容积与理论质量核算。
///
/// `head_type`: `"EHA"` / `"EHB"` / `"THA"` / `"SDH"` / `"HHA"`；
/// `h2_override`: 传入 `Some(v)` 覆盖推荐直边，否则按 GB/T 25198-2023 5.1.2 自动取 25/40/0 mm；
/// `density_kg_m3`: 默认碳钢 7850.0 kg/m³。
pub fn head_standard_spec(
    head_type: &str,
    dn_mm: f64,
    thickness_mm: f64,
    h2_override: Option<f64>,
    density_kg_m3: f64,
) -> Option<HeadStandardSpec> {
    if dn_mm <= 0.0 || thickness_mm <= 0.0 || density_kg_m3 <= 0.0 {
        return None;
    }
    let ht_u = head_type.trim().to_ascii_uppercase();
    let htype: &'static str = match ht_u.as_str() {
        "EHA" | "ELLIPTICAL" => "EHA",
        "EHB" => "EHB",
        "THA" | "TORISPHERICAL" => "THA",
        "SDH" | "SPHERICAL_DISHED" => "SDH",
        "HHA" | "HEMISPHERICAL" => "HHA",
        _ => return None,
    };

    // EHB 为外径基准，内径 Di = Do - 2t；其余按内径基准 Di = DN
    let di = if htype == "EHB" {
        (dn_mm - 2.0 * thickness_mm).max(1.0)
    } else {
        dn_mm
    };
    let do_mm = di + 2.0 * thickness_mm;
    let dm = di + thickness_mm;
    let h2 = h2_override.unwrap_or_else(|| head_recommended_h2_mm(htype, dn_mm));

    // 各型封头曲面深度 hi、曲面表面积系数 k_a（相对 πR²）与曲面容积系数 k_v（相对 πR²·hi）
    let (hi, inner_crown_a, outer_crown_a, mid_crown_a, inner_crown_v) = match htype {
        "EHA" | "EHB" => {
            // 标准 2:1 椭球：A_crown = π*r^2 * 1.380172998, V_crown = (2/3)*π*r^2*hi
            const K_ELL: f64 = 1.380_172_998;
            let hi_i = di * 0.25;
            let ri = di * 0.5;
            let ro = do_mm * 0.5;
            let rm = dm * 0.5;
            (
                hi_i,
                PI * ri * ri * K_ELL,
                PI * ro * ro * K_ELL,
                PI * rm * rm * K_ELL,
                (2.0 / 3.0) * PI * ri * ri * hi_i,
            )
        }
        "THA" => {
            // GB/T 25198-2023 标准碟形（Ri = Di, r = 0.10*Di）：hi ≈ 0.1935*Di
            let hi_i = di * 0.1935;
            const K_THA: f64 = 1.244;
            let ri = di * 0.5;
            let ro = do_mm * 0.5;
            let rm = dm * 0.5;
            (
                hi_i,
                PI * ri * ri * K_THA,
                PI * ro * ro * K_THA,
                PI * rm * rm * K_THA,
                0.0998 * di * di * di,
            )
        }
        "SDH" => {
            // GB/T 25198-2023 球冠形封头（Ri = 0.9*Di）：hi = Ri - sqrt(Ri^2 - (Di/2)^2) ≈ 0.1516*Di
            let r_sph_i = 0.9 * di;
            let hi_i = r_sph_i - (r_sph_i * r_sph_i - (di * 0.5).powi(2)).sqrt();
            let r_sph_o = r_sph_i + thickness_mm;
            let hi_o = r_sph_o - (r_sph_o * r_sph_o - (do_mm * 0.5).powi(2)).sqrt().max(0.0);
            let r_sph_m = r_sph_i + 0.5 * thickness_mm;
            let hi_m = r_sph_m - (r_sph_m * r_sph_m - (dm * 0.5).powi(2)).sqrt().max(0.0);
            (
                hi_i,
                2.0 * PI * r_sph_i * hi_i,
                2.0 * PI * r_sph_o * hi_o,
                2.0 * PI * r_sph_m * hi_m,
                (PI * hi_i * hi_i / 3.0) * (3.0 * r_sph_i - hi_i),
            )
        }
        "HHA" => {
            // 半球形封头：hi = Di/2, A = 2πR^2, V = (2/3)πR^3
            let ri = di * 0.5;
            let ro = do_mm * 0.5;
            let rm = dm * 0.5;
            (
                ri,
                2.0 * PI * ri * ri,
                2.0 * PI * ro * ro,
                2.0 * PI * rm * rm,
                (2.0 / 3.0) * PI * ri * ri * ri,
            )
        }
        _ => unreachable!(),
    };

    let inner_a_mm2 = inner_crown_a + PI * di * h2;
    let outer_a_mm2 = outer_crown_a + PI * do_mm * h2;
    let mid_a_mm2 = mid_crown_a + PI * dm * h2;
    let inner_v_mm3 = inner_crown_v + PI * (di * 0.5).powi(2) * h2;

    let blank_dia = (4.0 * mid_a_mm2 / PI).sqrt();
    let mass_kg = (mid_a_mm2 * thickness_mm * 1e-9) * density_kg_m3;

    Some(HeadStandardSpec {
        standard: "GB/T 25198-2023",
        head_type: htype,
        dn_mm,
        thickness_mm,
        hi_mm: (hi * 10.0).round() / 10.0,
        h2_mm: h2,
        total_height_mm: ((hi + h2) * 10.0).round() / 10.0,
        inner_area_m2: (inner_a_mm2 * 1e-6 * 1000.0).round() / 1000.0,
        outer_area_m2: (outer_a_mm2 * 1e-6 * 1000.0).round() / 1000.0,
        inner_volume_m3: (inner_v_mm3 * 1e-9 * 10000.0).round() / 10000.0,
        blank_dia_mm: blank_dia.round(),
        mass_kg: (mass_kg * 10.0).round() / 10.0,
    })
}

/// NB/T 11025-2022《补强圈》附录 A 表 A.1 标准补强圈全参数记录。
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct RepadStandardSpec {
    pub standard: &'static str,
    pub dn_mm: f64,
    /// 对应标准无缝钢管外径（A 系列，mm）
    pub pipe_od_mm: f64,
    /// 补强圈内径 D1（常规取管外径 + 2 mm 装配间隙，mm）
    pub inner_d1_mm: f64,
    /// 补强圈标准外径 D2（NB/T 11025-2022 表 A.1，mm）
    pub outer_d2_mm: f64,
    /// 信号检漏螺纹孔规格（NB/T 11025-2022 要求至少 1 个 M10）
    pub tell_tale_hole: &'static str,
    /// 补强圈厚度（mm）
    pub thickness_mm: f64,
    /// 单面环形净面积（cm²）
    pub ring_area_cm2: f64,
    /// 按给定厚度与密度计算的理论质量（kg）
    pub mass_kg: f64,
}

/// NB/T 11025-2022《补强圈》表 A.1 基础数据：(DN, 接管A系列外径, 补强圈外径D2)。
pub const REPAD_NBT11025_TABLE: &[(f64, f64, f64)] = &[
    (50.0, 60.3, 130.0),
    (65.0, 76.1, 160.0),
    (80.0, 88.9, 180.0),
    (100.0, 114.3, 200.0),
    (125.0, 139.7, 250.0),
    (150.0, 168.3, 300.0),
    (175.0, 193.7, 350.0),
    (200.0, 219.1, 400.0),
    (225.0, 244.5, 440.0),
    (250.0, 273.0, 480.0),
    (300.0, 323.9, 550.0),
    (350.0, 355.6, 620.0),
    (400.0, 406.4, 680.0),
    (450.0, 457.0, 760.0),
    (500.0, 508.0, 840.0),
    (600.0, 610.0, 980.0),
];

/// NB/T 11025-2022《补强圈》附录 A 表 A.1 开孔补强圈标准外径 D2（mm），按接管 DN 查表（DN50~DN600）。
pub fn repad_standard_od(dn: f64) -> Option<f64> {
    REPAD_NBT11025_TABLE
        .iter()
        .find(|(d, _, _)| (*d - dn).abs() < 1e-6)
        .map(|(_, _, d2)| *d2)
}

/// 查询 NB/T 11025-2022 补强圈完整尺寸与理论质量（未收录 DN 返回 `None`）。
pub fn repad_standard_spec(
    dn_mm: f64,
    thickness_mm: f64,
    density_kg_m3: f64,
) -> Option<RepadStandardSpec> {
    if thickness_mm <= 0.0 || density_kg_m3 <= 0.0 {
        return None;
    }
    let &(dn, pod, d2) = REPAD_NBT11025_TABLE
        .iter()
        .find(|(d, _, _)| (*d - dn_mm).abs() < 1e-6)?;
    // NB/T 11025-2022 图 1：A/B/D/E 型补强圈内径 D1 = 接管外径 do + (3~5) mm
    let d1 = (pod + 4.0).floor();
    let area_mm2 = PI * 0.25 * (d2 * d2 - d1 * d1);
    let mass_kg = (area_mm2 * thickness_mm * 1e-9) * density_kg_m3;
    Some(RepadStandardSpec {
        standard: "NB/T 11025-2022",
        dn_mm: dn,
        pipe_od_mm: pod,
        inner_d1_mm: d1,
        outer_d2_mm: d2,
        tell_tale_hole: "M10",
        thickness_mm,
        ring_area_cm2: (area_mm2 * 1e-2 * 10.0).round() / 10.0,
        mass_kg: (mass_kg * 100.0).round() / 100.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nbt11025_2022_table_a1_matches_official_pdf() {
        assert_eq!(repad_standard_od(50.0), Some(130.0));
        assert_eq!(repad_standard_od(150.0), Some(300.0));
        assert_eq!(repad_standard_od(200.0), Some(400.0));
        assert_eq!(repad_standard_od(600.0), Some(980.0));
        assert_eq!(repad_standard_od(550.0), None);

        let r150 = repad_standard_spec(150.0, 12.0, 7850.0).unwrap();
        assert_eq!(r150.outer_d2_mm, 300.0);
        assert_eq!(r150.inner_d1_mm, 172.0);
        assert!(r150.inner_d1_mm - r150.pipe_od_mm >= 3.0 && r150.inner_d1_mm - r150.pipe_od_mm <= 5.0);
        assert!(r150.mass_kg > 4.0 && r150.mass_kg < 5.5);
    }

    #[test]
    fn gbt25198_head_specs_all_types_valid() {
        let eha2400 = head_standard_spec("EHA", 2400.0, 16.0, None, 7850.0).unwrap();
        assert_eq!(eha2400.hi_mm, 600.0);
        assert_eq!(eha2400.h2_mm, 40.0);
        assert!(eha2400.inner_area_m2 > 6.4 && eha2400.inner_area_m2 < 6.8);
        assert!(eha2400.outer_area_m2 > eha2400.inner_area_m2);
        assert!(eha2400.mass_kg > 800.0 && eha2400.mass_kg < 900.0);

        let sdh = head_standard_spec("SDH", 1600.0, 12.0, None, 7850.0).unwrap();
        assert_eq!(sdh.h2_mm, 0.0);
        assert!(sdh.hi_mm > 235.0 && sdh.hi_mm < 250.0);

        let hha = head_standard_spec("HHA", 2000.0, 20.0, None, 7850.0).unwrap();
        assert_eq!(hha.hi_mm, 1000.0);
        assert_eq!(hha.h2_mm, 0.0);
    }
}
