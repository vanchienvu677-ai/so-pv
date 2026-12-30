//! GB/T 150.4-2024 表 4 焊后热处理（PWHT）判定与 NB/T 47041 裙座地脚螺栓座尺寸表。
//!
//! 单一真源对齐：
//! - `huyang-pv/crates/pv-standards/src/pwht.rs`（严格零静默回退：未收录牌号一律返回 `Unknown` 待人工核定）
//! - `huyang-pv/crates/pv-standards/src/skirt_chair_tables.rs`（M24×3 ~ M90×6 共 12 档）

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "rule", content = "threshold_mm")]
pub enum PwhtRule {
    RequiredByThickness(f64),
    MandatoryAnyThickness,
    AvoidOrProhibited,
    Unknown,
}

/// PWHT 判定上下文（GB/T 150.4-2024 表 4 + 8.4.3 b)/c)）。
#[derive(Debug, Clone, Copy, Default)]
pub struct PwhtContext {
    /// 设计温度（℃）；09MnNiDR/09MnNiD、15MnNiNbDR、20MnMoD 的低温分档必需。
    pub design_temp_c: Option<f64>,
    /// 8.4.3 b) 设计文件注明有应力腐蚀压力容器。
    pub stress_corrosion: bool,
    /// 8.4.3 c) 盛装毒性为极度危害介质。
    pub extreme_hazard: bool,
    /// 表 4 焊前预热至 100℃ 以上（Fe-1-1/Fe-1-2/Fe-1-3/Fe-1-4 的 >38 口径）。
    pub preheated_100c: bool,
}

fn normalize_pwht_grade(material: &str) -> String {
    material.trim().to_uppercase().replace(' ', "")
}

fn is_austenitic_or_duplex_stainless(m: &str) -> bool {
    m.contains("304")
        || m.contains("316")
        || m.contains("321")
        || m.contains("310")
        || m.contains("347")
        || m.contains("S304")
        || m.contains("S316")
        || m.contains("S347")
        || m.contains("S31254")
        || m.contains("254SMO")
        || m.contains("06CR19NI10")
        || m.contains("022CR17NI12MO2")
        || m.contains("2205")
        || m.contains("S22053")
        || m.contains("2507")
        || m.contains("S25073")
}

fn is_nonferrous(m: &str) -> bool {
    m.contains("N08904")
        || m.contains("904L")
        || m.contains("C276")
        || m.contains("C-276")
        || m.contains("N10276")
        || m.contains("N06625")
        || m.contains("N08825")
        || m.contains("N04400")
        || m.contains("TA1")
        || m.contains("TA2")
        || m.contains("TA9")
        || m.contains("TA10")
        || m.contains("R60702")
        || m.contains("5083")
        || m.contains("3003")
        || m.contains("HSN70")
        || m == "T2"
}

/// 8.4.3 c) 仅适用于非合金钢、低合金钢制压力容器（含基层复合板）；奥氏体/双相/铁素体不锈钢与有色金属不在此列。
fn is_non_alloy_or_low_alloy_steel(m: &str) -> bool {
    !(is_austenitic_or_duplex_stainless(m)
        || is_nonferrous(m)
        || m.contains("S11306")
        || m.contains("S11348")
        || m.contains("S11972"))
}

fn pwht_temp_band(base: &str) -> Option<(f64, f64)> {
    if base.contains("09MNNID") || base.contains("15MNNINBDR") {
        Some((20.0, -45.0))
    } else if base.contains("20MNMOD") {
        Some((20.0, -30.0))
    } else {
        None
    }
}

/// 依据 GB/T 150.4-2024 表 4 判定牌号 PWHT 规则（材料维度，不含设计温度/介质条件）。
pub fn gb150_pwht_rule(material: &str) -> PwhtRule {
    let m = normalize_pwht_grade(material);
    if let Some((base, _)) = m.split_once('+') {
        return gb150_pwht_rule(base);
    }
    if is_austenitic_or_duplex_stainless(&m) || is_nonferrous(&m) {
        return PwhtRule::AvoidOrProhibited;
    }
    // 06Ni9DR/9NI 不在表 4 中；8.4.6 仅豁免铬镍奥氏体型/奥氏体-铁素体型不锈钢，无依据判为可免除。
    if m.contains("06NI9DR") || m == "9NI" {
        return PwhtRule::Unknown;
    }
    if m.contains("09MNNID") || m.contains("15MNNINBDR") || m.contains("20MNMOD") {
        return PwhtRule::RequiredByThickness(20.0);
    }
    if m.contains("16MND") {
        return PwhtRule::RequiredByThickness(25.0);
    }
    if m.contains("S11306") || m.contains("S11348") || m.contains("S11972") {
        return PwhtRule::RequiredByThickness(10.0);
    }
    if m.contains("CRMO")
        || m.contains("15CR")
        || m.contains("14CR")
        || m.contains("12CR")
        || m.contains("08NI3D")
        || m.contains("13MNNIMOR")
        || m.contains("18MNMO")
        || m.contains("20MNNIMO")
        || m.contains("20MNMO")
        || m.contains("15NICU")
        || m.contains("09CRCUSB")
        || m.contains("08CR2ALMO")
        || m.contains("10CR9MO")
    {
        return PwhtRule::MandatoryAnyThickness;
    }
    if m.contains("Q235")
        || m.contains("Q245")
        || m.contains("Q345")
        || m.contains("Q355")
        || m.contains("Q370")
        || m.contains("Q420")
        || m.contains("Q490")
        || m.contains("16MNR")
        || m == "16MN"
        || m.contains("20R")
        || m.contains("20G")
        || m.contains("20#")
        || m == "20"
        || m == "10"
        || m.contains("12MNNIVR")
        || m.contains("08MNNIMO")
        || m.contains("10NI3MO")
        || m.contains("SA-516")
        || m.contains("SA-537")
    {
        return PwhtRule::RequiredByThickness(32.0);
    }
    PwhtRule::Unknown
}

/// 依据 GB/T 150.4-2024 表 4 与 8.4.3 b)/c) 完整判定是否需要 PWHT；未收录牌号或缺少必需的设计温度返回 `None`。
pub fn gb150_pwht_required_with_context(
    material: &str,
    thickness_mm: f64,
    ctx: PwhtContext,
) -> Option<bool> {
    if !thickness_mm.is_finite() || thickness_mm <= 0.0 {
        return Some(false);
    }
    let m = normalize_pwht_grade(material);
    let base = m.split_once('+').map(|(b, _)| b).unwrap_or(m.as_str());
    if ctx.stress_corrosion {
        return Some(true);
    }
    if ctx.extreme_hazard && is_non_alloy_or_low_alloy_steel(base) {
        return Some(true);
    }
    if let Some((limit_mm, temp_limit_c)) = pwht_temp_band(base) {
        if thickness_mm > limit_mm {
            return Some(true);
        }
        return match ctx.design_temp_c {
            Some(t) if t < temp_limit_c => Some(true),
            Some(_) => Some(false),
            None => None,
        };
    }
    match gb150_pwht_rule(base) {
        PwhtRule::RequiredByThickness(limit) => {
            let eff = if ctx.preheated_100c && (limit - 32.0).abs() < 1e-9 {
                38.0
            } else {
                limit
            };
            Some(thickness_mm > eff)
        }
        PwhtRule::MandatoryAnyThickness => Some(true),
        PwhtRule::AvoidOrProhibited => Some(false),
        PwhtRule::Unknown => None,
    }
}

/// 返回需进行 PWHT 的厚度门槛（0.0 表示任意厚度必须；None 表示未收录/可免除）。
pub fn gb150_pwht_threshold_mm(material: &str, ctx: PwhtContext) -> Option<f64> {
    let m = normalize_pwht_grade(material);
    let base = m.split_once('+').map(|(b, _)| b).unwrap_or(m.as_str());
    if ctx.stress_corrosion || (ctx.extreme_hazard && is_non_alloy_or_low_alloy_steel(base)) {
        return Some(0.0);
    }
    if let Some((limit_mm, temp_limit_c)) = pwht_temp_band(base) {
        return Some(if ctx.design_temp_c.is_some_and(|t| t < temp_limit_c) {
            0.0
        } else {
            limit_mm
        });
    }
    match gb150_pwht_rule(base) {
        PwhtRule::RequiredByThickness(limit) => {
            Some(if ctx.preheated_100c && (limit - 32.0).abs() < 1e-9 {
                38.0
            } else {
                limit
            })
        }
        PwhtRule::MandatoryAnyThickness => Some(0.0),
        PwhtRule::AvoidOrProhibited | PwhtRule::Unknown => None,
    }
}

/// 判定给定牌号在焊缝/名义壁厚 `thickness_mm` 下是否需要 PWHT；未收录牌号/缺少设计温度返回 `None`（待人工核定）。
#[allow(dead_code)]
pub fn gb150_pwht_required(material: &str, thickness_mm: f64) -> Option<bool> {
    gb150_pwht_required_with_context(material, thickness_mm, PwhtContext::default())
}

/// 依据 GB/T 150.4-2024 表 4（含设计温度判定，如 09MnNiDR 低于 -45℃ 任意厚度均需 PWHT）判定是否需要 PWHT。
#[allow(dead_code)]
pub fn gb150_pwht_required_with_temp(
    material: &str,
    thickness_mm: f64,
    design_temp_c: Option<f64>,
) -> Option<bool> {
    gb150_pwht_required_with_context(
        material,
        thickness_mm,
        PwhtContext {
            design_temp_c,
            ..Default::default()
        },
    )
}

/// NB/T 47041-2014《塔式容器》标准释义地脚螺栓座表（12 档 M24~M90）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct SkirtChairDimRecord {
    pub bolt_spec: &'static str,
    pub bolt_dia_mm: u32,
    pub height_a_mm: f64,
    pub outer_margin_b_mm: f64,
    pub inner_margin_c_mm: f64,
    pub cap_width_d_mm: f64,
    pub cap_width_wide_d_mm: f64,
    pub rib_clear_span_l3_mm: f64,
    pub rib_thickness_mm: f64,
    pub cap_thickness_mm: f64,
    pub pad_thickness_mm: f64,
    pub pad_width_l1_mm: f64,
    pub pad_inner_l5_mm: f64,
    pub pad_slot_l4_mm: f64,
    /// 垫板地脚螺栓孔直径 d2（mm，标准释义表 d2，约 d+3）
    pub bolt_hole_d2_mm: f64,
    /// 盖板地脚螺栓孔直径 d3（mm，标准释义表 d3，字段名为历史兼容保留）
    pub washer_od_d3_mm: f64,
    /// 基础环板地脚螺栓孔直径 d4（mm，标准释义表 d4，字段名为历史兼容保留）
    pub cap_hole_d4_mm: f64,
    pub base_ring_ref_thk_mm: f64,
}

/// 数据来源：NB/T 47041-2014 标准释义地脚螺栓座表（非正文表 11）。
pub const SKIRT_CHAIR_DIM_STANDARDS: &[SkirtChairDimRecord] = &[
    SkirtChairDimRecord {
        bolt_spec: "M24×3",
        bolt_dia_mm: 24,
        height_a_mm: 200.0,
        outer_margin_b_mm: 55.0,
        inner_margin_c_mm: 45.0,
        cap_width_d_mm: 160.0,
        cap_width_wide_d_mm: 190.0,
        rib_clear_span_l3_mm: 70.0,
        rib_thickness_mm: 12.0,
        cap_thickness_mm: 16.0,
        pad_thickness_mm: 12.0,
        pad_width_l1_mm: 130.0,
        pad_inner_l5_mm: 100.0,
        pad_slot_l4_mm: 50.0,
        bolt_hole_d2_mm: 27.0,
        washer_od_d3_mm: 40.0,
        cap_hole_d4_mm: 50.0,
        base_ring_ref_thk_mm: 16.0,
    },
    SkirtChairDimRecord {
        bolt_spec: "M27×3",
        bolt_dia_mm: 27,
        height_a_mm: 200.0,
        outer_margin_b_mm: 60.0,
        inner_margin_c_mm: 50.0,
        cap_width_d_mm: 170.0,
        cap_width_wide_d_mm: 200.0,
        rib_clear_span_l3_mm: 75.0,
        rib_thickness_mm: 12.0,
        cap_thickness_mm: 18.0,
        pad_thickness_mm: 12.0,
        pad_width_l1_mm: 140.0,
        pad_inner_l5_mm: 110.0,
        pad_slot_l4_mm: 60.0,
        bolt_hole_d2_mm: 30.0,
        washer_od_d3_mm: 43.0,
        cap_hole_d4_mm: 50.0,
        base_ring_ref_thk_mm: 16.0,
    },
    SkirtChairDimRecord {
        bolt_spec: "M30×3.5",
        bolt_dia_mm: 30,
        height_a_mm: 250.0,
        outer_margin_b_mm: 65.0,
        inner_margin_c_mm: 55.0,
        cap_width_d_mm: 180.0,
        cap_width_wide_d_mm: 210.0,
        rib_clear_span_l3_mm: 80.0,
        rib_thickness_mm: 14.0,
        cap_thickness_mm: 20.0,
        pad_thickness_mm: 14.0,
        pad_width_l1_mm: 150.0,
        pad_inner_l5_mm: 120.0,
        pad_slot_l4_mm: 70.0,
        bolt_hole_d2_mm: 33.0,
        washer_od_d3_mm: 45.0,
        cap_hole_d4_mm: 50.0,
        base_ring_ref_thk_mm: 16.0,
    },
    SkirtChairDimRecord {
        bolt_spec: "M36×4",
        bolt_dia_mm: 36,
        height_a_mm: 250.0,
        outer_margin_b_mm: 70.0,
        inner_margin_c_mm: 60.0,
        cap_width_d_mm: 200.0,
        cap_width_wide_d_mm: 230.0,
        rib_clear_span_l3_mm: 85.0,
        rib_thickness_mm: 16.0,
        cap_thickness_mm: 22.0,
        pad_thickness_mm: 16.0,
        pad_width_l1_mm: 160.0,
        pad_inner_l5_mm: 130.0,
        pad_slot_l4_mm: 80.0,
        bolt_hole_d2_mm: 39.0,
        washer_od_d3_mm: 50.0,
        cap_hole_d4_mm: 50.0,
        base_ring_ref_thk_mm: 16.0,
    },
    SkirtChairDimRecord {
        bolt_spec: "M42×4.5",
        bolt_dia_mm: 42,
        height_a_mm: 300.0,
        outer_margin_b_mm: 75.0,
        inner_margin_c_mm: 65.0,
        cap_width_d_mm: 210.0,
        cap_width_wide_d_mm: 240.0,
        rib_clear_span_l3_mm: 90.0,
        rib_thickness_mm: 18.0,
        cap_thickness_mm: 24.0,
        pad_thickness_mm: 18.0,
        pad_width_l1_mm: 170.0,
        pad_inner_l5_mm: 140.0,
        pad_slot_l4_mm: 90.0,
        bolt_hole_d2_mm: 45.0,
        washer_od_d3_mm: 60.0,
        cap_hole_d4_mm: 60.0,
        base_ring_ref_thk_mm: 16.0,
    },
    SkirtChairDimRecord {
        bolt_spec: "M48×5",
        bolt_dia_mm: 48,
        height_a_mm: 300.0,
        outer_margin_b_mm: 80.0,
        inner_margin_c_mm: 70.0,
        cap_width_d_mm: 220.0,
        cap_width_wide_d_mm: 260.0,
        rib_clear_span_l3_mm: 100.0,
        rib_thickness_mm: 20.0,
        cap_thickness_mm: 26.0,
        pad_thickness_mm: 20.0,
        pad_width_l1_mm: 190.0,
        pad_inner_l5_mm: 150.0,
        pad_slot_l4_mm: 100.0,
        bolt_hole_d2_mm: 51.0,
        washer_od_d3_mm: 65.0,
        cap_hole_d4_mm: 70.0,
        base_ring_ref_thk_mm: 16.0,
    },
    SkirtChairDimRecord {
        bolt_spec: "M56×5.5",
        bolt_dia_mm: 56,
        height_a_mm: 350.0,
        outer_margin_b_mm: 85.0,
        inner_margin_c_mm: 75.0,
        cap_width_d_mm: 240.0,
        cap_width_wide_d_mm: 280.0,
        rib_clear_span_l3_mm: 110.0,
        rib_thickness_mm: 22.0,
        cap_thickness_mm: 30.0,
        pad_thickness_mm: 22.0,
        pad_width_l1_mm: 210.0,
        pad_inner_l5_mm: 170.0,
        pad_slot_l4_mm: 110.0,
        bolt_hole_d2_mm: 59.0,
        washer_od_d3_mm: 75.0,
        cap_hole_d4_mm: 80.0,
        base_ring_ref_thk_mm: 16.0,
    },
    SkirtChairDimRecord {
        bolt_spec: "M64×6",
        bolt_dia_mm: 64,
        height_a_mm: 350.0,
        outer_margin_b_mm: 90.0,
        inner_margin_c_mm: 80.0,
        cap_width_d_mm: 260.0,
        cap_width_wide_d_mm: 300.0,
        rib_clear_span_l3_mm: 120.0,
        rib_thickness_mm: 22.0,
        cap_thickness_mm: 32.0,
        pad_thickness_mm: 24.0,
        pad_width_l1_mm: 220.0,
        pad_inner_l5_mm: 180.0,
        pad_slot_l4_mm: 120.0,
        bolt_hole_d2_mm: 67.0,
        washer_od_d3_mm: 85.0,
        cap_hole_d4_mm: 90.0,
        base_ring_ref_thk_mm: 16.0,
    },
    SkirtChairDimRecord {
        bolt_spec: "M72×6",
        bolt_dia_mm: 72,
        height_a_mm: 400.0,
        outer_margin_b_mm: 95.0,
        inner_margin_c_mm: 85.0,
        cap_width_d_mm: 280.0,
        cap_width_wide_d_mm: 320.0,
        rib_clear_span_l3_mm: 130.0,
        rib_thickness_mm: 24.0,
        cap_thickness_mm: 36.0,
        pad_thickness_mm: 26.0,
        pad_width_l1_mm: 240.0,
        pad_inner_l5_mm: 190.0,
        pad_slot_l4_mm: 130.0,
        bolt_hole_d2_mm: 75.0,
        washer_od_d3_mm: 95.0,
        cap_hole_d4_mm: 100.0,
        base_ring_ref_thk_mm: 16.0,
    },
    SkirtChairDimRecord {
        bolt_spec: "M76×6",
        bolt_dia_mm: 76,
        height_a_mm: 400.0,
        outer_margin_b_mm: 100.0,
        inner_margin_c_mm: 90.0,
        cap_width_d_mm: 290.0,
        cap_width_wide_d_mm: 340.0,
        rib_clear_span_l3_mm: 135.0,
        rib_thickness_mm: 24.0,
        cap_thickness_mm: 40.0,
        pad_thickness_mm: 26.0,
        pad_width_l1_mm: 250.0,
        pad_inner_l5_mm: 200.0,
        pad_slot_l4_mm: 140.0,
        bolt_hole_d2_mm: 79.0,
        washer_od_d3_mm: 100.0,
        cap_hole_d4_mm: 110.0,
        base_ring_ref_thk_mm: 16.0,
    },
    SkirtChairDimRecord {
        bolt_spec: "M80×6",
        bolt_dia_mm: 80,
        height_a_mm: 450.0,
        outer_margin_b_mm: 105.0,
        inner_margin_c_mm: 95.0,
        cap_width_d_mm: 310.0,
        cap_width_wide_d_mm: 360.0,
        rib_clear_span_l3_mm: 140.0,
        rib_thickness_mm: 26.0,
        cap_thickness_mm: 40.0,
        pad_thickness_mm: 28.0,
        pad_width_l1_mm: 270.0,
        pad_inner_l5_mm: 220.0,
        pad_slot_l4_mm: 150.0,
        bolt_hole_d2_mm: 83.0,
        washer_od_d3_mm: 110.0,
        cap_hole_d4_mm: 120.0,
        base_ring_ref_thk_mm: 16.0,
    },
    SkirtChairDimRecord {
        bolt_spec: "M90×6",
        bolt_dia_mm: 90,
        height_a_mm: 450.0,
        outer_margin_b_mm: 115.0,
        inner_margin_c_mm: 105.0,
        cap_width_d_mm: 330.0,
        cap_width_wide_d_mm: 380.0,
        rib_clear_span_l3_mm: 150.0,
        rib_thickness_mm: 28.0,
        cap_thickness_mm: 46.0,
        pad_thickness_mm: 30.0,
        pad_width_l1_mm: 280.0,
        pad_inner_l5_mm: 230.0,
        pad_slot_l4_mm: 160.0,
        bolt_hole_d2_mm: 93.0,
        washer_od_d3_mm: 120.0,
        cap_hole_d4_mm: 130.0,
        base_ring_ref_thk_mm: 16.0,
    },
];

pub fn find_skirt_chair_dim(bolt_spec: &str) -> Option<&'static SkirtChairDimRecord> {
    let digits: String = bolt_spec
        .trim()
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(char::is_ascii_digit)
        .collect();
    let dia: u32 = digits.parse().ok()?;
    SKIRT_CHAIR_DIM_STANDARDS
        .iter()
        .find(|r| r.bolt_dia_mm == dia)
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Gb985GrooveRec {
    pub standard: &'static str,
    pub table: &'static str,
    pub item_no: u32,
    pub groove_type: &'static str,
    pub double_sided: bool,
    pub thickness_min_mm: f64,
    pub thickness_max_mm: Option<f64>,
    pub total_groove_angle_deg: f64,
    pub root_gap_mm: f64,
    pub root_face_mm: f64,
    pub u_root_radius_mm: f64,
}

/// GB/T 985.1-2008 / GB/T 985.2-2008 推荐焊缝坡口尺寸表（23 条原表记录，对齐 `gb985_grooves.json`）。
pub const GB985_GROOVES: &[Gb985GrooveRec] = &[
    Gb985GrooveRec {
        standard: "GB/T 985.1-2008",
        table: "表1 单面对接焊坡口",
        item_no: 1,
        groove_type: "SquareI",
        double_sided: false,
        thickness_min_mm: 0.0,
        thickness_max_mm: Some(2.0),
        total_groove_angle_deg: 0.0,
        root_gap_mm: 0.0,
        root_face_mm: 0.0,
        u_root_radius_mm: 0.0,
    },
    Gb985GrooveRec {
        standard: "GB/T 985.1-2008",
        table: "表1 单面对接焊坡口",
        item_no: 2,
        groove_type: "SquareI",
        double_sided: false,
        thickness_min_mm: 0.0,
        thickness_max_mm: Some(4.0),
        total_groove_angle_deg: 0.0,
        root_gap_mm: 2.0,
        root_face_mm: 0.0,
        u_root_radius_mm: 0.0,
    },
    Gb985GrooveRec {
        standard: "GB/T 985.1-2008",
        table: "表1 单面对接焊坡口",
        item_no: 2,
        groove_type: "SquareI",
        double_sided: false,
        thickness_min_mm: 3.0,
        thickness_max_mm: Some(8.0),
        total_groove_angle_deg: 0.0,
        root_gap_mm: 5.5,
        root_face_mm: 0.0,
        u_root_radius_mm: 0.0,
    },
    Gb985GrooveRec {
        standard: "GB/T 985.1-2008",
        table: "表1 单面对接焊坡口",
        item_no: 4,
        groove_type: "SingleV",
        double_sided: false,
        thickness_min_mm: 3.0,
        thickness_max_mm: Some(10.0),
        total_groove_angle_deg: 50.0,
        root_gap_mm: 2.0,
        root_face_mm: 1.0,
        u_root_radius_mm: 0.0,
    },
    Gb985GrooveRec {
        standard: "GB/T 985.1-2008",
        table: "表1 单面对接焊坡口",
        item_no: 6,
        groove_type: "SingleV",
        double_sided: false,
        thickness_min_mm: 5.0,
        thickness_max_mm: Some(40.0),
        total_groove_angle_deg: 60.0,
        root_gap_mm: 2.5,
        root_face_mm: 2.0,
        u_root_radius_mm: 0.0,
    },
    Gb985GrooveRec {
        standard: "GB/T 985.1-2008",
        table: "表1 单面对接焊坡口",
        item_no: 7,
        groove_type: "SingleU",
        double_sided: false,
        thickness_min_mm: 12.0,
        thickness_max_mm: None,
        total_groove_angle_deg: 20.0,
        root_gap_mm: 2.0,
        root_face_mm: 0.0,
        u_root_radius_mm: 6.0,
    },
    Gb985GrooveRec {
        standard: "GB/T 985.1-2008",
        table: "表1 单面对接焊坡口",
        item_no: 9,
        groove_type: "SingleU",
        double_sided: false,
        thickness_min_mm: 12.0,
        thickness_max_mm: None,
        total_groove_angle_deg: 20.0,
        root_gap_mm: 2.0,
        root_face_mm: 2.0,
        u_root_radius_mm: 6.0,
    },
    Gb985GrooveRec {
        standard: "GB/T 985.1-2008",
        table: "表2 双面对接焊坡口",
        item_no: 1,
        groove_type: "SquareI",
        double_sided: true,
        thickness_min_mm: 0.0,
        thickness_max_mm: Some(8.0),
        total_groove_angle_deg: 0.0,
        root_gap_mm: 2.0,
        root_face_mm: 0.0,
        u_root_radius_mm: 0.0,
    },
    Gb985GrooveRec {
        standard: "GB/T 985.1-2008",
        table: "表2 双面对接焊坡口",
        item_no: 2,
        groove_type: "SingleV",
        double_sided: true,
        thickness_min_mm: 3.0,
        thickness_max_mm: Some(40.0),
        total_groove_angle_deg: 60.0,
        root_gap_mm: 2.0,
        root_face_mm: 1.0,
        u_root_radius_mm: 0.0,
    },
    Gb985GrooveRec {
        standard: "GB/T 985.1-2008",
        table: "表2 双面对接焊坡口",
        item_no: 4,
        groove_type: "DoubleX",
        double_sided: true,
        thickness_min_mm: 10.0,
        thickness_max_mm: None,
        total_groove_angle_deg: 60.0,
        root_gap_mm: 2.0,
        root_face_mm: 3.0,
        u_root_radius_mm: 0.0,
    },
    Gb985GrooveRec {
        standard: "GB/T 985.1-2008",
        table: "表2 双面对接焊坡口",
        item_no: 5,
        groove_type: "DoubleX",
        double_sided: true,
        thickness_min_mm: 10.0,
        thickness_max_mm: None,
        total_groove_angle_deg: 60.0,
        root_gap_mm: 2.0,
        root_face_mm: 1.5,
        u_root_radius_mm: 0.0,
    },
    Gb985GrooveRec {
        standard: "GB/T 985.1-2008",
        table: "表2 双面对接焊坡口",
        item_no: 6,
        groove_type: "SingleU",
        double_sided: true,
        thickness_min_mm: 12.0,
        thickness_max_mm: None,
        total_groove_angle_deg: 20.0,
        root_gap_mm: 2.0,
        root_face_mm: 5.0,
        u_root_radius_mm: 6.0,
    },
    Gb985GrooveRec {
        standard: "GB/T 985.1-2008",
        table: "表2 双面对接焊坡口",
        item_no: 7,
        groove_type: "DoubleU",
        double_sided: true,
        thickness_min_mm: 30.0,
        thickness_max_mm: None,
        total_groove_angle_deg: 20.0,
        root_gap_mm: 2.0,
        root_face_mm: 3.0,
        u_root_radius_mm: 6.0,
    },
    Gb985GrooveRec {
        standard: "GB/T 985.1-2008",
        table: "表3 角焊缝的接头形式(单面焊)",
        item_no: 1,
        groove_type: "FilletSingle",
        double_sided: false,
        thickness_min_mm: 2.0,
        thickness_max_mm: None,
        total_groove_angle_deg: 90.0,
        root_gap_mm: 0.0,
        root_face_mm: 0.0,
        u_root_radius_mm: 0.0,
    },
    Gb985GrooveRec {
        standard: "GB/T 985.1-2008",
        table: "表4 角焊缝的接头形式(双面焊)",
        item_no: 3,
        groove_type: "FilletDouble",
        double_sided: true,
        thickness_min_mm: 2.0,
        thickness_max_mm: None,
        total_groove_angle_deg: 90.0,
        root_gap_mm: 0.0,
        root_face_mm: 0.0,
        u_root_radius_mm: 0.0,
    },
    Gb985GrooveRec {
        standard: "GB/T 985.2-2008",
        table: "表1 单面对接焊坡口",
        item_no: 1,
        groove_type: "SquareI",
        double_sided: false,
        thickness_min_mm: 3.0,
        thickness_max_mm: Some(12.0),
        total_groove_angle_deg: 0.0,
        root_gap_mm: 2.5,
        root_face_mm: 0.0,
        u_root_radius_mm: 0.0,
    },
    Gb985GrooveRec {
        standard: "GB/T 985.2-2008",
        table: "表1 单面对接焊坡口",
        item_no: 2,
        groove_type: "SingleV",
        double_sided: false,
        thickness_min_mm: 10.0,
        thickness_max_mm: Some(20.0),
        total_groove_angle_deg: 40.0,
        root_gap_mm: 6.0,
        root_face_mm: 1.5,
        u_root_radius_mm: 0.0,
    },
    Gb985GrooveRec {
        standard: "GB/T 985.2-2008",
        table: "表1 单面对接焊坡口",
        item_no: 6,
        groove_type: "SingleU",
        double_sided: false,
        thickness_min_mm: 30.0,
        thickness_max_mm: None,
        total_groove_angle_deg: 14.0,
        root_gap_mm: 2.0,
        root_face_mm: 2.5,
        u_root_radius_mm: 7.0,
    },
    Gb985GrooveRec {
        standard: "GB/T 985.2-2008",
        table: "表2 双面对接焊坡口",
        item_no: 1,
        groove_type: "SquareI",
        double_sided: true,
        thickness_min_mm: 3.0,
        thickness_max_mm: Some(20.0),
        total_groove_angle_deg: 0.0,
        root_gap_mm: 1.0,
        root_face_mm: 0.0,
        u_root_radius_mm: 0.0,
    },
    Gb985GrooveRec {
        standard: "GB/T 985.2-2008",
        table: "表2 双面对接焊坡口",
        item_no: 2,
        groove_type: "SingleV",
        double_sided: true,
        thickness_min_mm: 10.0,
        thickness_max_mm: Some(35.0),
        total_groove_angle_deg: 50.0,
        root_gap_mm: 2.0,
        root_face_mm: 6.0,
        u_root_radius_mm: 0.0,
    },
    Gb985GrooveRec {
        standard: "GB/T 985.2-2008",
        table: "表2 双面对接焊坡口",
        item_no: 4,
        groove_type: "DoubleX",
        double_sided: true,
        thickness_min_mm: 16.0,
        thickness_max_mm: None,
        total_groove_angle_deg: 55.0,
        root_gap_mm: 2.0,
        root_face_mm: 6.0,
        u_root_radius_mm: 0.0,
    },
    Gb985GrooveRec {
        standard: "GB/T 985.2-2008",
        table: "表2 双面对接焊坡口",
        item_no: 5,
        groove_type: "SingleU",
        double_sided: true,
        thickness_min_mm: 30.0,
        thickness_max_mm: None,
        total_groove_angle_deg: 16.0,
        root_gap_mm: 2.0,
        root_face_mm: 6.0,
        u_root_radius_mm: 7.0,
    },
    Gb985GrooveRec {
        standard: "GB/T 985.2-2008",
        table: "表2 双面对接焊坡口",
        item_no: 6,
        groove_type: "DoubleU",
        double_sided: true,
        thickness_min_mm: 50.0,
        thickness_max_mm: None,
        total_groove_angle_deg: 16.0,
        root_gap_mm: 2.0,
        root_face_mm: 6.0,
        u_root_radius_mm: 7.0,
    },
];

/// 按标准号（`"985.1"` 手工/气保焊 或 `"985.2"` 埋弧焊）、坡口型式与母材厚度查询最匹配的原表推荐坡口。
pub fn recommend_gb985_groove(
    standard_filter: Option<&str>,
    groove_type: &str,
    thickness_mm: f64,
) -> Option<&'static Gb985GrooveRec> {
    if !thickness_mm.is_finite() || thickness_mm <= 0.0 {
        return None;
    }
    let std_q = standard_filter.map(str::trim).filter(|s| !s.is_empty());
    GB985_GROOVES
        .iter()
        .filter(|r| {
            std_q.is_none_or(|q| r.standard.contains(q))
                && r.groove_type.eq_ignore_ascii_case(groove_type.trim())
                && thickness_mm >= r.thickness_min_mm - 1e-9
                && r.thickness_max_mm
                    .is_none_or(|max_t| thickness_mm <= max_t + 1e-9)
        })
        .min_by(|a, b| {
            let a_span = a.thickness_max_mm.unwrap_or(1000.0) - a.thickness_min_mm;
            let b_span = b.thickness_max_mm.unwrap_or(1000.0) - b.thickness_min_mm;
            a_span
                .partial_cmp(&b_span)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.item_no.cmp(&b.item_no))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pwht_skirt_chair_and_gb985_groove_anchors() {
        assert_eq!(gb150_pwht_required("Q345R", 34.0), Some(true));
        assert_eq!(gb150_pwht_required("Q345R", 32.0), Some(false));
        assert_eq!(gb150_pwht_required("Q245R", 20.0), Some(false));
        assert_eq!(gb150_pwht_required("Q245R", 36.0), Some(true));
        assert_eq!(gb150_pwht_required("20", 34.0), Some(true));
        assert_eq!(gb150_pwht_required("15CrMoR", 8.0), Some(true));
        assert_eq!(gb150_pwht_required("08Ni3DR", 10.0), Some(true));
        assert_eq!(gb150_pwht_required("16MnDR", 26.0), Some(true));
        assert_eq!(gb150_pwht_required("16MnDR", 24.0), Some(false));
        assert_eq!(gb150_pwht_required("09MnNiDR", 22.0), Some(true));
        // 不传设计温度时不得判为可免除（低温 < -45℃ 任意厚度均需 PWHT）
        assert_eq!(gb150_pwht_required("09MnNiDR", 18.0), None);
        assert_eq!(gb150_pwht_required_with_temp("09MnNiDR", 18.0, Some(-20.0)), Some(false));
        assert_eq!(gb150_pwht_required_with_temp("09MnNiDR", 18.0, Some(-45.0)), Some(false));
        assert_eq!(gb150_pwht_required_with_temp("09MnNiDR", 14.0, Some(-50.0)), Some(true));
        assert_eq!(gb150_pwht_required_with_temp("15MnNiNbDR", 18.0, Some(-50.0)), Some(true));
        assert_eq!(gb150_pwht_required_with_temp("15MnNiNbDR", 18.0, Some(-20.0)), Some(false));
        assert_eq!(gb150_pwht_required_with_temp("20MnMoD", 18.0, Some(-35.0)), Some(true));
        assert_eq!(gb150_pwht_required_with_temp("20MnMoD", 18.0, Some(-25.0)), Some(false));
        assert_eq!(gb150_pwht_rule("06Ni9DR"), PwhtRule::Unknown);
        assert_eq!(gb150_pwht_required("06Ni9DR", 30.0), None);
        assert_eq!(gb150_pwht_rule("S11306"), PwhtRule::RequiredByThickness(10.0));
        assert_eq!(gb150_pwht_required("S11306", 8.0), Some(false));
        assert_eq!(gb150_pwht_required("S11306", 12.0), Some(true));
        assert_eq!(gb150_pwht_required("Q490R", 34.0), Some(true));
        assert_eq!(gb150_pwht_required_with_context("Q490R", 34.0, PwhtContext { preheated_100c: true, ..Default::default() }), Some(false));
        assert_eq!(gb150_pwht_required_with_context("Q345R", 10.0, PwhtContext { stress_corrosion: true, ..Default::default() }), Some(true));
        assert_eq!(gb150_pwht_required_with_context("Q345R", 10.0, PwhtContext { extreme_hazard: true, ..Default::default() }), Some(true));
        assert_eq!(gb150_pwht_required_with_context("S30408", 10.0, PwhtContext { extreme_hazard: true, ..Default::default() }), Some(false));
        assert_eq!(gb150_pwht_required("Q370R", 30.0), Some(false));
        assert_eq!(gb150_pwht_required("Q370R", 34.0), Some(true));
        assert_eq!(gb150_pwht_required("Q420R", 34.0), Some(true));
        assert_eq!(gb150_pwht_required("S30408", 60.0), Some(false));
        assert_eq!(gb150_pwht_required("C-276", 20.0), Some(false));
        assert_eq!(gb150_pwht_required("N10276", 20.0), Some(false));
        assert_eq!(gb150_pwht_required("S34778", 20.0), Some(false));
        assert_eq!(gb150_pwht_required("UNKNOWN_STEEL", 20.0), None);

        let m36 = find_skirt_chair_dim("M36").unwrap();
        assert_eq!(m36.rib_clear_span_l3_mm, 85.0);
        assert_eq!(m36.cap_width_d_mm, 200.0);
        assert!(find_skirt_chair_dim("M16").is_none());

        let v20 = recommend_gb985_groove(Some("985.1"), "SingleV", 20.0).unwrap();
        assert_eq!(v20.total_groove_angle_deg, 60.0);
        let du36 = recommend_gb985_groove(Some("985.1"), "DoubleU", 36.0).unwrap();
        assert_eq!(du36.u_root_radius_mm, 6.0);
        let saw_x = recommend_gb985_groove(Some("985.2"), "DoubleX", 24.0).unwrap();
        assert_eq!(saw_x.standard, "GB/T 985.2-2008");
        assert!(recommend_gb985_groove(Some("985.1"), "DoubleU", 2.0).is_none());
    }
}
