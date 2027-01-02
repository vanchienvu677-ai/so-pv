//! 常用 HG/T 20592-2009 PN10 PL 板式平焊法兰与无缝钢管基础参数（供非标槽接管与 BOM 共用）。

use serde::Serialize;

/// 常用公称通径接管尺寸（GB/T 8163 / HG/T 20553 B 系列）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct PipeSpec {
    pub dn: u32,
    pub od_mm: f64,
    pub wall_mm: f64,
    pub weight_kg_per_m: f64,
}

/// 常用 HG/T 20592-2009 PN10 PL（B 系列）板式平焊法兰尺寸。
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Pn10FlangeSpec {
    pub dn: u32,
    /// 法兰外径 D（mm）
    pub od_mm: f64,
    /// 螺栓中心圆直径 K（mm）
    pub pcd_mm: f64,
    /// 法兰厚度 C（mm）
    pub thickness_mm: f64,
    /// 螺栓孔数量
    pub bolt_count: u32,
    /// 螺栓孔径 L（mm）
    pub bolt_hole_mm: f64,
    /// 螺栓公称直径（如 16、20）
    pub bolt_size_mm: f64,
    /// 密封面外径（FF 全平面衬胶翻边基准）
    pub rf_od_mm: f64,
    /// 单片理论重量（kg）
    pub weight_kg: f64,
}

pub const PIPE_TABLE: &[PipeSpec] = &[
    PipeSpec { dn: 25, od_mm: 32.0, wall_mm: 3.0, weight_kg_per_m: 2.15 },
    PipeSpec { dn: 40, od_mm: 45.0, wall_mm: 3.5, weight_kg_per_m: 3.58 },
    PipeSpec { dn: 50, od_mm: 57.0, wall_mm: 3.5, weight_kg_per_m: 4.62 },
    PipeSpec { dn: 65, od_mm: 76.0, wall_mm: 4.0, weight_kg_per_m: 7.10 },
    PipeSpec { dn: 80, od_mm: 89.0, wall_mm: 4.0, weight_kg_per_m: 8.38 },
    PipeSpec { dn: 100, od_mm: 108.0, wall_mm: 4.5, weight_kg_per_m: 11.49 },
    PipeSpec { dn: 125, od_mm: 133.0, wall_mm: 4.5, weight_kg_per_m: 14.26 },
    PipeSpec { dn: 150, od_mm: 159.0, wall_mm: 5.0, weight_kg_per_m: 18.99 },
    PipeSpec { dn: 200, od_mm: 219.0, wall_mm: 6.0, weight_kg_per_m: 31.52 },
    PipeSpec { dn: 250, od_mm: 273.0, wall_mm: 7.0, weight_kg_per_m: 45.91 },
    PipeSpec { dn: 300, od_mm: 325.0, wall_mm: 8.0, weight_kg_per_m: 62.54 },
    PipeSpec { dn: 350, od_mm: 377.0, wall_mm: 8.0, weight_kg_per_m: 72.80 },
    PipeSpec { dn: 400, od_mm: 426.0, wall_mm: 8.0, weight_kg_per_m: 82.47 },
];

pub const PN10_FLANGE_TABLE: &[Pn10FlangeSpec] = &[
    Pn10FlangeSpec { dn: 25, od_mm: 115.0, pcd_mm: 85.0, thickness_mm: 16.0, bolt_count: 4, bolt_hole_mm: 14.0, bolt_size_mm: 12.0, rf_od_mm: 68.0, weight_kg: 1.00 },
    Pn10FlangeSpec { dn: 40, od_mm: 150.0, pcd_mm: 110.0, thickness_mm: 18.0, bolt_count: 4, bolt_hole_mm: 18.0, bolt_size_mm: 16.0, rf_od_mm: 88.0, weight_kg: 2.00 },
    Pn10FlangeSpec { dn: 50, od_mm: 160.0, pcd_mm: 125.0, thickness_mm: 16.0, bolt_count: 4, bolt_hole_mm: 18.0, bolt_size_mm: 16.0, rf_od_mm: 102.0, weight_kg: 2.35 },
    Pn10FlangeSpec { dn: 65, od_mm: 185.0, pcd_mm: 145.0, thickness_mm: 20.0, bolt_count: 8, bolt_hole_mm: 18.0, bolt_size_mm: 16.0, rf_od_mm: 122.0, weight_kg: 3.00 },
    Pn10FlangeSpec { dn: 80, od_mm: 195.0, pcd_mm: 160.0, thickness_mm: 18.0, bolt_count: 8, bolt_hole_mm: 18.0, bolt_size_mm: 16.0, rf_od_mm: 138.0, weight_kg: 3.60 },
    Pn10FlangeSpec { dn: 100, od_mm: 215.0, pcd_mm: 180.0, thickness_mm: 18.0, bolt_count: 8, bolt_hole_mm: 18.0, bolt_size_mm: 16.0, rf_od_mm: 158.0, weight_kg: 4.10 },
    Pn10FlangeSpec { dn: 125, od_mm: 245.0, pcd_mm: 210.0, thickness_mm: 20.0, bolt_count: 8, bolt_hole_mm: 18.0, bolt_size_mm: 16.0, rf_od_mm: 188.0, weight_kg: 5.55 },
    Pn10FlangeSpec { dn: 150, od_mm: 280.0, pcd_mm: 240.0, thickness_mm: 22.0, bolt_count: 8, bolt_hole_mm: 22.0, bolt_size_mm: 20.0, rf_od_mm: 212.0, weight_kg: 7.75 },
    Pn10FlangeSpec { dn: 200, od_mm: 335.0, pcd_mm: 295.0, thickness_mm: 24.0, bolt_count: 8, bolt_hole_mm: 22.0, bolt_size_mm: 20.0, rf_od_mm: 268.0, weight_kg: 10.60 },
    Pn10FlangeSpec { dn: 250, od_mm: 390.0, pcd_mm: 350.0, thickness_mm: 26.0, bolt_count: 12, bolt_hole_mm: 22.0, bolt_size_mm: 20.0, rf_od_mm: 320.0, weight_kg: 14.30 },
    Pn10FlangeSpec { dn: 300, od_mm: 440.0, pcd_mm: 400.0, thickness_mm: 26.0, bolt_count: 12, bolt_hole_mm: 22.0, bolt_size_mm: 20.0, rf_od_mm: 370.0, weight_kg: 16.90 },
    Pn10FlangeSpec { dn: 350, od_mm: 505.0, pcd_mm: 460.0, thickness_mm: 28.0, bolt_count: 16, bolt_hole_mm: 22.0, bolt_size_mm: 20.0, rf_od_mm: 430.0, weight_kg: 20.50 },
    Pn10FlangeSpec { dn: 400, od_mm: 565.0, pcd_mm: 515.0, thickness_mm: 32.0, bolt_count: 16, bolt_hole_mm: 26.0, bolt_size_mm: 24.0, rf_od_mm: 482.0, weight_kg: 27.50 },
];

pub fn find_pipe_spec(dn: u32) -> Option<PipeSpec> {
    PIPE_TABLE.iter().find(|r| r.dn == dn).copied()
}

pub fn find_pn10_flange(dn: u32) -> Option<Pn10FlangeSpec> {
    PN10_FLANGE_TABLE.iter().find(|r| r.dn == dn).copied()
}

/// 常见工程材料密度（kg/m³）。
pub fn material_density_kg_m3(material: &str) -> f64 {
    let m = material.trim().to_ascii_uppercase();
    if m.contains("S22053") || m.contains("2205") {
        7800.0
    } else if m.contains("316") || m.contains("S316") {
        7980.0
    } else if m.contains("304") || m.contains("S304") || m.contains("06CR19NI10") {
        7930.0
    } else if m.contains("FRP") || material.contains("玻璃钢") {
        1800.0
    } else if m == "PP" || m == "PPH" || m.starts_with("PP-") || material.contains("聚丙烯") {
        910.0
    } else if m == "PE" || m == "HDPE" || m == "UHMWPE" || material.contains("聚乙烯") {
        950.0
    } else if m == "PO" {
        920.0
    } else if m.contains("PTFE") || material.contains("四氟") {
        2200.0
    } else if material.contains("橡胶") || m.contains("IIR") || m.contains("NR") {
        1250.0
    } else {
        7850.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pn10_flange_and_pipe_lookup() {
        let f200 = find_pn10_flange(200).unwrap();
        assert_eq!(f200.od_mm, 335.0);
        assert_eq!(f200.pcd_mm, 295.0);
        assert_eq!(f200.bolt_count, 8);
        let p150 = find_pipe_spec(150).unwrap();
        assert_eq!(p150.od_mm, 159.0);
        // 新增口径核验
        for dn in [25, 40, 65, 350, 400] {
            assert!(find_pn10_flange(dn).is_some(), "缺少 PN10 法兰 DN{dn}");
        }
        assert!(find_pipe_spec(350).is_some());
        assert!(find_pipe_spec(400).is_some());
        // 材质密度核验
        assert_eq!(material_density_kg_m3("Q235B"), 7850.0);
        assert_eq!(material_density_kg_m3("S30408"), 7930.0);
        assert_eq!(material_density_kg_m3("S22053"), 7800.0);
        assert_eq!(material_density_kg_m3("PPH"), 910.0);
        assert_eq!(material_density_kg_m3("PP"), 910.0);
        assert_eq!(material_density_kg_m3("PE"), 950.0);
        assert_eq!(material_density_kg_m3("PO"), 920.0);
        assert_eq!(material_density_kg_m3("PTFE"), 2200.0);
    }
}
