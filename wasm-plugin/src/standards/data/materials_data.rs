//! 压力容器与特种防腐衬里设备全系材质及钢衬标准数据表。
//!
//! 密度与衬里口径对齐 `huyang-pv/crates/pv-standards/src/material_density.rs`
//! 与 `lining_parts.rs`（单一真源）：
//! - 碳钢/低合金/低温/铬钼钢：7850 kg/m³；
//! - 奥氏体 304/321：7930 kg/m³，316L/316/310S：7980 kg/m³，双相钢 2205/2507：7800 kg/m³；
//! - 超级奥氏体 904L/254SMO：8000 kg/m³，钛 TA1/TA2/TA9/TA10：4510 kg/m³；
//! - 镍基合金（625/825/C-276/400）：8140~8890 kg/m³，锆 R60702：6510，铜 T2：8960，铝 5083：2660；
//! - 钢衬衬里（PTFE/PFA/FEP/ETFE/PVDF/ECTFE、PO/PE/HDPE/UHMWPE/PP/PVC/CPVC、NR/IIR/CR/EPDM、
//!   玻璃鳞片/搪玻璃/耐酸砖/石墨/耐磨陶瓷）含默认衬厚、密度、温度上限、负压适用性与通气检漏孔红线。

use crate::craft::plugin::types::PluginError;
use crate::error::invalid;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MaterialInfo {
    pub grade: &'static str,
    pub category: &'static str,
    pub standard: &'static str,
    pub density_kg_m3: f64,
    pub host_material: &'static str,
    pub is_crmo: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LiningSpec {
    pub code: &'static str,
    pub name_cn: &'static str,
    pub standard: &'static str,
    pub default_thickness_mm: f64,
    pub density_kg_m3: f64,
    pub max_temp_c: f64,
    pub vacuum_safe: bool,
    /// 是否允许开设 Φ6 通气检漏孔（玻璃鳞片为 false——工艺红线禁开孔）
    pub vent_hole_allowed: bool,
}

pub const MATERIALS: &[MaterialInfo] = &[
    // 碳素钢与低合金钢
    MaterialInfo {
        grade: "Q235B",
        category: "碳素结构钢",
        standard: "GB/T 3274-2017",
        density_kg_m3: 7850.0,
        host_material: "Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "Q235C",
        category: "碳素结构钢",
        standard: "GB/T 3274-2017",
        density_kg_m3: 7850.0,
        host_material: "Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "Q245R",
        category: "碳素容器钢",
        standard: "GB/T 713.2-2023",
        density_kg_m3: 7850.0,
        host_material: "Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "10",
        category: "优质碳素钢换热管",
        standard: "GB/T 9948-2025",
        density_kg_m3: 7850.0,
        host_material: "Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "20",
        category: "优质碳素钢",
        standard: "GB/T 9948-2025",
        density_kg_m3: 7850.0,
        host_material: "Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "20#",
        category: "优质碳素钢",
        standard: "GB/T 9948-2025",
        density_kg_m3: 7850.0,
        host_material: "Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "20G",
        category: "锅炉管用碳钢",
        standard: "GB/T 5310-2023",
        density_kg_m3: 7850.0,
        host_material: "Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "Q345R",
        category: "低合金容器钢",
        standard: "GB/T 713.2-2023",
        density_kg_m3: 7850.0,
        host_material: "Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "Q370R",
        category: "高强低合金容器钢",
        standard: "GB/T 713.2-2023",
        density_kg_m3: 7850.0,
        host_material: "Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "Q420R",
        category: "低合金容器钢",
        standard: "GB/T 713.2-2023",
        density_kg_m3: 7850.0,
        host_material: "Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "Q355B",
        category: "低合金结构钢",
        standard: "GB/T 1591-2018",
        density_kg_m3: 7850.0,
        host_material: "Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "Q355D",
        category: "低温低合金结构钢",
        standard: "GB/T 1591-2018",
        density_kg_m3: 7850.0,
        host_material: "Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "16MNR",
        category: "低合金容器钢(历史兼容别名,现行Q345R)",
        standard: "GB/T 713.2-2023 (历史兼容别名)",
        density_kg_m3: 7850.0,
        host_material: "Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "16MN",
        category: "低合金锻件/钢管",
        standard: "NB/T 47008-2017",
        density_kg_m3: 7850.0,
        host_material: "Steel",
        is_crmo: false,
    },
    // 低温钢
    MaterialInfo {
        grade: "16MNDR",
        category: "低温容器钢(-40℃)",
        standard: "GB/T 713.3-2023",
        density_kg_m3: 7850.0,
        host_material: "Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "09MNNIDR",
        category: "低温容器钢(-70℃)",
        standard: "GB/T 713.3-2023",
        density_kg_m3: 7850.0,
        host_material: "Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "08NI3DR",
        category: "3.5Ni低温容器钢(-100℃)",
        standard: "GB/T 713.4-2023",
        density_kg_m3: 7850.0,
        host_material: "Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "06NI9DR",
        category: "9Ni深冷钢(-196℃)",
        standard: "GB/T 713.4-2023",
        density_kg_m3: 7850.0,
        host_material: "Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "9NI",
        category: "9Ni深冷钢(-196℃)",
        standard: "GB/T 713.4-2023",
        density_kg_m3: 7850.0,
        host_material: "Steel",
        is_crmo: false,
    },
    // 铬钼耐热/抗氢钢（NB/T 11025 §1.3 禁补强圈）
    MaterialInfo {
        grade: "15CRMOR",
        category: "铬钼耐热钢",
        standard: "GB/T 713.2-2023",
        density_kg_m3: 7850.0,
        host_material: "Steel",
        is_crmo: true,
    },
    MaterialInfo {
        grade: "14CR1MOR",
        category: "铬钼抗氢钢",
        standard: "GB/T 713.2-2023",
        density_kg_m3: 7850.0,
        host_material: "Steel",
        is_crmo: true,
    },
    MaterialInfo {
        grade: "12CR2MO1R",
        category: "2.25Cr-1Mo临氢钢",
        standard: "GB/T 713.2-2023",
        density_kg_m3: 7850.0,
        host_material: "Steel",
        is_crmo: true,
    },
    MaterialInfo {
        grade: "12CR2MO1VR",
        category: "加氢反应器用钢",
        standard: "GB/T 713.2-2023",
        density_kg_m3: 7850.0,
        host_material: "Steel",
        is_crmo: true,
    },
    // 奥氏体不锈钢
    MaterialInfo {
        grade: "S30408",
        category: "奥氏体不锈钢",
        standard: "GB/T 713.7-2023",
        density_kg_m3: 7930.0,
        host_material: "Stainless Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "06CR19NI10",
        category: "奥氏体不锈钢",
        standard: "GB/T 713.7-2023",
        density_kg_m3: 7930.0,
        host_material: "Stainless Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "S30403",
        category: "超低碳奥氏体不锈钢",
        standard: "GB/T 713.7-2023",
        density_kg_m3: 7930.0,
        host_material: "Stainless Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "S31603",
        category: "含钼超低碳不锈钢",
        standard: "GB/T 713.7-2023",
        density_kg_m3: 7980.0,
        host_material: "Stainless Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "022CR17NI12MO2",
        category: "含钼超低碳不锈钢",
        standard: "GB/T 713.7-2023",
        density_kg_m3: 7980.0,
        host_material: "Stainless Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "S31608",
        category: "含钼奥氏体不锈钢",
        standard: "GB/T 713.7-2023",
        density_kg_m3: 7980.0,
        host_material: "Stainless Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "S32168",
        category: "钛稳定化不锈钢",
        standard: "GB/T 713.7-2023",
        density_kg_m3: 7930.0,
        host_material: "Stainless Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "S34778",
        category: "铌稳定化耐热不锈钢",
        standard: "GB/T 713.7-2023",
        density_kg_m3: 7930.0,
        host_material: "Stainless Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "S31008",
        category: "耐高温奥氏体不锈钢",
        standard: "GB/T 713.7-2023",
        density_kg_m3: 7980.0,
        host_material: "Stainless Steel",
        is_crmo: false,
    },
    // 双相不锈钢与超级奥氏体
    MaterialInfo {
        grade: "S22053",
        category: "双相不锈钢(2205)",
        standard: "GB/T 713.7-2023",
        density_kg_m3: 7800.0,
        host_material: "Stainless Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "2205",
        category: "双相不锈钢(2205)",
        standard: "GB/T 713.7-2023",
        density_kg_m3: 7800.0,
        host_material: "Stainless Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "S25073",
        category: "超级双相钢(2507)",
        standard: "GB/T 713.7-2023",
        density_kg_m3: 7800.0,
        host_material: "Stainless Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "2507",
        category: "超级双相钢(2507)",
        standard: "GB/T 713.7-2023",
        density_kg_m3: 7800.0,
        host_material: "Stainless Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "N08904",
        category: "超级奥氏体(904L)",
        standard: "GB/T 713.7-2023",
        density_kg_m3: 8000.0,
        host_material: "Stainless Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "904L",
        category: "超级奥氏体(904L)",
        standard: "GB/T 713.7-2023",
        density_kg_m3: 8000.0,
        host_material: "Stainless Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "S31254",
        category: "超级奥氏体(254SMO)",
        standard: "ASTM A240",
        density_kg_m3: 8000.0,
        host_material: "Stainless Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "254SMO",
        category: "超级奥氏体(254SMO)",
        standard: "ASTM A240",
        density_kg_m3: 8000.0,
        host_material: "Stainless Steel",
        is_crmo: false,
    },
    // 钛及钛合金
    MaterialInfo {
        grade: "TA1",
        category: "工业纯钛",
        standard: "GB/T 3621-2022",
        density_kg_m3: 4510.0,
        host_material: "Titanium",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "TA2",
        category: "工业纯钛",
        standard: "GB/T 3621-2022",
        density_kg_m3: 4510.0,
        host_material: "Titanium",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "TA9",
        category: "钛钯合金(Ti-0.2Pd)",
        standard: "GB/T 3621-2022",
        density_kg_m3: 4510.0,
        host_material: "Titanium",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "TA10",
        category: "钛钼镍合金",
        standard: "GB/T 3621-2022",
        density_kg_m3: 4510.0,
        host_material: "Titanium",
        is_crmo: false,
    },
    // 镍基耐蚀合金（宿主材质映射至 Stainless Steel 保证 SolidCraft 内置材质库兼容）
    MaterialInfo {
        grade: "N06625",
        category: "镍基合金(Inconel 625)",
        standard: "ASTM B443",
        density_kg_m3: 8440.0,
        host_material: "Stainless Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "N08825",
        category: "镍基合金(Incoloy 825)",
        standard: "ASTM B424",
        density_kg_m3: 8140.0,
        host_material: "Stainless Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "N10276",
        category: "哈氏合金(C-276)",
        standard: "ASTM B575",
        density_kg_m3: 8890.0,
        host_material: "Stainless Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "C-276",
        category: "哈氏合金(C-276)",
        standard: "ASTM B575",
        density_kg_m3: 8890.0,
        host_material: "Stainless Steel",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "N04400",
        category: "蒙乃尔合金(Monel 400)",
        standard: "ASTM B127",
        density_kg_m3: 8830.0,
        host_material: "Stainless Steel",
        is_crmo: false,
    },
    // 锆、铜、铝
    MaterialInfo {
        grade: "R60702",
        category: "工业纯锆(Zr702)",
        standard: "GB/T 21183-2017",
        density_kg_m3: 6510.0,
        host_material: "Titanium",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "T2",
        category: "紫铜",
        standard: "GB/T 2040-2017",
        density_kg_m3: 8960.0,
        host_material: "Copper",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "HSN70-1",
        category: "锡黄铜",
        standard: "GB/T 8890-2015",
        density_kg_m3: 8540.0,
        host_material: "Copper",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "5083",
        category: "防锈铝合金",
        standard: "GB/T 3880.2-2024",
        density_kg_m3: 2660.0,
        host_material: "Aluminum",
        is_crmo: false,
    },
    MaterialInfo {
        grade: "3003",
        category: "防锈铝合金",
        standard: "GB/T 3880.2-2024",
        density_kg_m3: 2730.0,
        host_material: "Aluminum",
        is_crmo: false,
    },
];

pub const LININGS: &[LiningSpec] = &[
    // 氟塑料（密度与 huyang-pv/lining_parts.rs 单一真源一致）
    LiningSpec {
        code: "PTFE",
        name_cn: "聚四氟乙烯(F4)",
        standard: "HG/T 4088-2024",
        default_thickness_mm: 3.0,
        density_kg_m3: 2180.0,
        max_temp_c: 180.0,
        vacuum_safe: false,
        vent_hole_allowed: true,
    },
    LiningSpec {
        code: "PFA",
        name_cn: "可熔性聚四氟乙烯",
        standard: "HG/T 4088-2024",
        default_thickness_mm: 3.0,
        density_kg_m3: 2150.0,
        max_temp_c: 200.0,
        vacuum_safe: true,
        vent_hole_allowed: true,
    },
    LiningSpec {
        code: "FEP",
        name_cn: "聚全氟乙丙烯(F46)",
        standard: "HG/T 4088-2024",
        default_thickness_mm: 2.5,
        density_kg_m3: 2150.0,
        max_temp_c: 150.0,
        vacuum_safe: true,
        vent_hole_allowed: true,
    },
    LiningSpec {
        code: "ETFE",
        name_cn: "乙烯-四氟乙烯(F40)",
        standard: "HG/T 4088-2024",
        default_thickness_mm: 2.5,
        density_kg_m3: 1720.0,
        max_temp_c: 150.0,
        vacuum_safe: true,
        vent_hole_allowed: true,
    },
    LiningSpec {
        code: "PVDF",
        name_cn: "聚偏氟乙烯(F2)",
        standard: "HG/T 4088-2024",
        default_thickness_mm: 3.0,
        density_kg_m3: 1780.0,
        max_temp_c: 120.0,
        vacuum_safe: true,
        vent_hole_allowed: true,
    },
    LiningSpec {
        code: "ECTFE",
        name_cn: "哈拉(F30)",
        standard: "HG/T 4088-2024",
        default_thickness_mm: 2.0,
        density_kg_m3: 1680.0,
        max_temp_c: 140.0,
        vacuum_safe: true,
        vent_hole_allowed: true,
    },
    // 聚烯烃（PO 密度 930 与 lining_parts.rs 对齐）
    LiningSpec {
        code: "PO",
        name_cn: "改性聚烯烃滚塑衬里",
        standard: "HG/T 4088-2024",
        default_thickness_mm: 16.0,
        density_kg_m3: 930.0,
        max_temp_c: 95.0,
        vacuum_safe: true,
        vent_hole_allowed: true,
    },
    LiningSpec {
        code: "HDPE",
        name_cn: "高密度聚乙烯衬里",
        standard: "HG/T 4088-2024",
        default_thickness_mm: 14.0,
        density_kg_m3: 950.0,
        max_temp_c: 80.0,
        vacuum_safe: true,
        vent_hole_allowed: true,
    },
    LiningSpec {
        code: "UHMWPE",
        name_cn: "超高分子量聚乙烯耐磨衬里",
        standard: "HG/T 4088-2024",
        default_thickness_mm: 12.0,
        density_kg_m3: 935.0,
        max_temp_c: 80.0,
        vacuum_safe: true,
        vent_hole_allowed: true,
    },
    LiningSpec {
        code: "PP",
        name_cn: "聚丙烯/PPH板衬",
        standard: "HG/T 4088-2024",
        default_thickness_mm: 6.0,
        density_kg_m3: 910.0,
        max_temp_c: 100.0,
        vacuum_safe: true,
        vent_hole_allowed: true,
    },
    LiningSpec {
        code: "PVC",
        name_cn: "硬聚氯乙烯板衬",
        standard: "HG/T 4088-2024",
        default_thickness_mm: 5.0,
        density_kg_m3: 1420.0,
        max_temp_c: 60.0,
        vacuum_safe: true,
        vent_hole_allowed: true,
    },
    LiningSpec {
        code: "CPVC",
        name_cn: "氯化聚氯乙烯板衬",
        standard: "HG/T 4088-2024",
        default_thickness_mm: 5.0,
        density_kg_m3: 1550.0,
        max_temp_c: 90.0,
        vacuum_safe: true,
        vent_hole_allowed: true,
    },
    // 橡胶衬里
    LiningSpec {
        code: "NR",
        name_cn: "天然硬/软橡胶衬里",
        standard: "HG/T 20677-2013",
        default_thickness_mm: 4.0,
        density_kg_m3: 1250.0,
        max_temp_c: 85.0,
        vacuum_safe: true,
        vent_hole_allowed: true,
    },
    LiningSpec {
        code: "IIR",
        name_cn: "丁基/溴化丁基橡胶衬里",
        standard: "HG/T 20677-2013",
        default_thickness_mm: 4.0,
        density_kg_m3: 1200.0,
        max_temp_c: 100.0,
        vacuum_safe: true,
        vent_hole_allowed: true,
    },
    LiningSpec {
        code: "CR",
        name_cn: "氯丁橡胶衬里",
        standard: "HG/T 20677-2013",
        default_thickness_mm: 4.0,
        density_kg_m3: 1350.0,
        max_temp_c: 95.0,
        vacuum_safe: true,
        vent_hole_allowed: true,
    },
    LiningSpec {
        code: "EPDM",
        name_cn: "三元乙丙橡胶衬里",
        standard: "HG/T 20677-2013",
        default_thickness_mm: 4.0,
        density_kg_m3: 1150.0,
        max_temp_c: 110.0,
        vacuum_safe: true,
        vent_hole_allowed: true,
    },
    // 玻璃鳞片与无机非金属（玻璃鳞片禁开 Φ6 通气孔）
    LiningSpec {
        code: "GLASS_FLAKE",
        name_cn: "乙烯基玻璃鳞片衬里",
        standard: "HG/T 3797-2006",
        default_thickness_mm: 2.0,
        density_kg_m3: 1450.0,
        max_temp_c: 120.0,
        vacuum_safe: true,
        vent_hole_allowed: false,
    },
    LiningSpec {
        code: "GLASS",
        name_cn: "搪玻璃瓷层",
        standard: "GB/T 25025-2025",
        default_thickness_mm: 1.4,
        density_kg_m3: 2500.0,
        max_temp_c: 200.0,
        vacuum_safe: true,
        vent_hole_allowed: false,
    },
    LiningSpec {
        code: "BRICK",
        name_cn: "耐酸砖/辉绿岩板衬里",
        standard: "HG/T 20676-1990",
        default_thickness_mm: 65.0,
        density_kg_m3: 2450.0,
        max_temp_c: 180.0,
        vacuum_safe: true,
        vent_hole_allowed: false,
    },
    LiningSpec {
        code: "GRAPHITE",
        name_cn: "不透性石墨板衬里",
        standard: "GB/T 21432-2021",
        default_thickness_mm: 30.0,
        density_kg_m3: 1850.0,
        max_temp_c: 170.0,
        vacuum_safe: true,
        vent_hole_allowed: false,
    },
    LiningSpec {
        code: "AL2O3",
        name_cn: "耐磨氧化铝陶瓷衬里",
        standard: "Q/HY-CERAMIC",
        default_thickness_mm: 12.0,
        density_kg_m3: 3600.0,
        max_temp_c: 350.0,
        vacuum_safe: true,
        vent_hole_allowed: false,
    },
];

fn norm_lining_alias(raw: &str) -> String {
    let s = raw.trim().to_ascii_uppercase().replace(' ', "");
    match s.as_str() {
        "F4" | "聚四氟乙烯" | "四氟" => "PTFE".into(),
        "F46" => "FEP".into(),
        "F40" => "ETFE".into(),
        "F2" => "PVDF".into(),
        "F30" | "HALAR" => "ECTFE".into(),
        "PE" | "聚乙烯" => "HDPE".into(),
        "PPH" | "聚丙烯" => "PP".into(),
        "RUBBER" | "天然橡胶" | "衬胶" => "NR".into(),
        "BIIR" | "丁基胶" | "丁基橡胶" => "IIR".into(),
        "氯丁胶" | "氯丁橡胶" => "CR".into(),
        "三元乙丙" => "EPDM".into(),
        "玻璃鳞片" | "VEGF" => "GLASS_FLAKE".into(),
        "搪玻璃" | "搪瓷" => "GLASS".into(),
        "耐酸砖" | "耐酸瓷砖" => "BRICK".into(),
        "石墨" | "不透性石墨" => "GRAPHITE".into(),
        "陶瓷" | "耐磨陶瓷" => "AL2O3".into(),
        other => other.to_string(),
    }
}

pub fn lookup_material(grade: &str) -> Option<&'static MaterialInfo> {
    let g = grade.trim().to_ascii_uppercase().replace(' ', "");
    MATERIALS.iter().find(|m| m.grade == g)
}

pub fn lookup_lining(code: &str) -> Option<&'static LiningSpec> {
    let k = norm_lining_alias(code);
    LININGS.iter().find(|l| l.code == k)
}

/// 解析复合板或钢衬牌号，如 `Q345R+S30408`、`Q235B+PO`、`Q235B+UHMWPE`、`钢衬PTFE`。
pub fn split_composite(grade: &str) -> (String, Option<String>) {
    let trimmed = grade.trim();
    if let Some(rest) = trimmed.strip_prefix("钢衬") {
        return ("Q235B".to_string(), Some(rest.trim().to_string()));
    }
    if let Some((base, clad)) = trimmed.split_once('+') {
        return (base.trim().to_string(), Some(clad.trim().to_string()));
    }
    (trimmed.to_string(), None)
}

pub fn lining_spec(grade: &str) -> Option<&'static LiningSpec> {
    let (_, second) = split_composite(grade);
    second.as_deref().and_then(lookup_lining)
}

pub fn is_crmo_steel(grade: &str) -> bool {
    let (base, clad) = split_composite(grade);
    let base_crmo = lookup_material(&base).map(|m| m.is_crmo).unwrap_or(false)
        || base.to_ascii_uppercase().contains("CRMO");
    let clad_crmo = clad
        .as_deref()
        .and_then(lookup_material)
        .map(|m| m.is_crmo)
        .unwrap_or(false);
    base_crmo || clad_crmo
}

/// 牌号 → SolidCraft 宿主内置材质名（保证全部金属、复合板与钢衬牌号均可正常赋材）。
pub fn host_material(grade: &str) -> Result<&'static str, PluginError> {
    let trimmed = grade.trim();
    if trimmed.is_empty() {
        return Err(invalid("material", "材质不能为空"));
    }
    let (base, second) = split_composite(trimmed);
    if let Some(sec) = second {
        // 若第二项是金属复层（不锈钢/钛等），视觉取复层对应宿主材质；
        // 若第二项是非金属衬里（PTFE/PO/UHMWPE/橡胶/搪玻璃等），视觉取钢基体材质。
        if let Some(clad_m) = lookup_material(&sec) {
            return Ok(clad_m.host_material);
        }
        if lookup_lining(&sec).is_some() {
            return Ok(lookup_material(&base)
                .map(|m| m.host_material)
                .unwrap_or("Steel"));
        }
        let su = sec.to_ascii_uppercase();
        if su.contains("S304") || su.contains("S316") || su.contains("304") || su.contains("316") {
            return Ok("Stainless Steel");
        }
        if su.contains("TA1") || su.contains("TA2") || su.contains("TA9") || su.contains("TA10") {
            return Ok("Titanium");
        }
        return Ok("Steel");
    }

    if let Some(m) = lookup_material(&base) {
        return Ok(m.host_material);
    }
    if lookup_lining(&base).is_some() {
        return Ok("Steel");
    }
    Err(invalid(
        "material",
        format!("暂不支持材质 {trimmed}；支持常用碳钢/低合金/低温/铬钼/不锈钢/双相钢/钛/镍基及复合板/钢衬牌号"),
    ))
}

/// 理论密度（kg/m³）：单金属取精确牌号密度，复合板取加权工程密度，钢衬返回基体密度（衬层重由 `lining_spec` 叠加）。
pub fn density_kg_m3(grade: &str) -> f64 {
    let (base, second) = split_composite(grade);
    if let Some(sec) = second {
        if lookup_lining(&sec).is_some() {
            return lookup_material(&base)
                .map(|m| m.density_kg_m3)
                .unwrap_or(7850.0);
        }
        if let Some(clad_m) = lookup_material(&sec) {
            if clad_m.density_kg_m3 < 5000.0 {
                return 7180.0; // 钛钢复合板工程近似密度
            }
            return 7870.0; // 不锈钢/镍基复合板工程近似密度
        }
        return 7870.0;
    }
    lookup_material(&base)
        .map(|m| m.density_kg_m3)
        .unwrap_or(7850.0)
}

/// 衬里管口法兰相对无衬法兰的推荐螺柱加长量 ΔL（mm），对齐 `huyang-pv/lining_parts.rs`。
pub fn lining_flange_bolt_extra_mm(dn_mm: f64) -> f64 {
    if dn_mm <= 40.0 {
        10.0
    } else if dn_mm <= 150.0 {
        15.0
    } else if dn_mm <= 300.0 {
        20.0
    } else {
        25.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VentHoleBossSpec {
    pub lining_code: &'static str,
    pub vent_hole_allowed: bool,
    pub hole_dia_mm: f64,
    pub boss_spec: &'static str,
    pub unit_weight_kg: f64,
}

/// 通气检漏孔 / 检漏短管标准件（对齐 `huyang-pv/lining_parts.rs`；玻璃鳞片禁开孔红线）。
pub fn find_vent_hole_boss(lining_code: &str) -> Option<VentHoleBossSpec> {
    let lin = lookup_lining(lining_code)?;
    if !lin.vent_hole_allowed {
        return Some(VentHoleBossSpec {
            lining_code: lin.code,
            vent_hole_allowed: false,
            hole_dia_mm: 0.0,
            boss_spec: "严禁开孔（工艺红线禁开 Φ6 通气孔）",
            unit_weight_kg: 0.0,
        });
    }
    let (spec, kg) = match lin.code {
        "PTFE" | "PFA" | "FEP" | "ETFE" | "PVDF" | "ECTFE" => ("Φ18×4 L=35 (带M10丝堵)", 0.14),
        "PO" | "HDPE" | "UHMWPE" | "PP" | "PVC" | "CPVC" => ("Φ14×3 L=25 (常压排气孔)", 0.08),
        _ => ("Φ16×3.5 L=30 (衬胶检漏孔)", 0.10),
    };
    Some(VentHoleBossSpec {
        lining_code: lin.code,
        vent_hole_allowed: true,
        hole_dia_mm: 6.0,
        boss_spec: spec,
        unit_weight_kg: kg,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_full_metallic_and_alloy_densities() {
        assert_eq!(density_kg_m3("Q345R"), 7850.0);
        assert_eq!(density_kg_m3("09MnNiDR"), 7850.0);
        assert_eq!(density_kg_m3("S30408"), 7930.0);
        assert_eq!(density_kg_m3("S31603"), 7980.0);
        assert_eq!(density_kg_m3("2205"), 7800.0);
        assert_eq!(density_kg_m3("TA2"), 4510.0);
        assert_eq!(density_kg_m3("N10276"), 8890.0);
        assert_eq!(density_kg_m3("5083"), 2660.0);
        assert!(is_crmo_steel("12Cr2Mo1R"));
        assert!(!is_crmo_steel("Q345R"));
    }

    #[test]
    fn resolves_steel_lined_and_clad_composites() {
        let ptfe = lining_spec("Q345R+PTFE").unwrap();
        assert_eq!(ptfe.density_kg_m3, 2180.0);
        assert!(!ptfe.vacuum_safe);
        assert!(ptfe.vent_hole_allowed);

        let po = lining_spec("钢衬PO").unwrap();
        assert_eq!(po.density_kg_m3, 930.0);

        let uhmwpe = lining_spec("Q235B+UHMWPE").unwrap();
        assert_eq!(uhmwpe.density_kg_m3, 935.0);

        let gf = lining_spec("Q235B+玻璃鳞片").unwrap();
        assert!(!gf.vent_hole_allowed);

        assert_eq!(host_material("Q235B+UHMWPE").unwrap(), "Steel");
        assert_eq!(host_material("Q345R+S31603").unwrap(), "Stainless Steel");
        assert_eq!(density_kg_m3("Q345R+TA2"), 7180.0);
    }
}
