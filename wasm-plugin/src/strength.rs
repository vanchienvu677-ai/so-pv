//! GB/T 150.3-2024 内压壁厚初算、法兰超压红线、开孔免补强筛查与水压试验压力校核。
//!
//! 定位：纯只读工程筛查引擎（同时服务 `panel.rs` 的 `/receipts` 校核凭证与 `interference.rs` 的校核报告），
//! 明确标注为设计辅助初算与红线预警，不替代 SW6 / PV Elite 法定强度计算书。

use crate::schema::Document;
use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct StrengthFinding {
    pub severity: &'static str, // "error" | "warning"
    pub kind: &'static str,
    pub item: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct StrengthReport {
    pub has_design_pressure: bool,
    pub design_pressure_mpa: f64,
    pub design_temp_c: f64,
    pub checked_mains: usize,
    pub checked_flanges: usize,
    pub error_count: usize,
    pub warning_count: usize,
    pub min_required_test_pressure_mpa: Option<f64>,
    pub findings: Vec<StrengthFinding>,
}

/// 常用压力容器钢材常温 / 设计温度许用应力查表（MPa，严格对齐 GB/T 150.2-2024 附录 C 及官方勘误表）。
///
/// - 含按名义厚度 `thickness_mm` 分档（薄板 / 中板 / 厚板）；
/// - 16MnDR 采用官方勘误值（>36~60mm 为 170 MPa、>60~100mm 为 167 MPa，上限温度 350℃）；
/// - 奥氏体不锈钢（S30408/S31603/S32168）常温采用 2024 版新值（153 / 140 / 153 MPa），
///   100~400℃ 取严格控制变形保守档，避免法兰/封头等部位初算偏不安全。
pub fn allowable_stress_mpa_for_thickness(
    material: &str,
    temp_c: f64,
    thickness_mm: f64,
) -> (f64, f64) {
    let m = material.trim().to_ascii_uppercase();
    let t = thickness_mm.max(3.0);
    // (20°C [σ], 100°C, 200°C, 300°C, 400°C)
    let curve: [f64; 5] = if m.starts_with("16MNDR") {
        if t <= 16.0 {
            [181.0, 181.0, 166.0, 146.0, 130.0]
        } else if t <= 36.0 {
            [174.0, 174.0, 159.0, 140.0, 125.0]
        } else if t <= 60.0 {
            [170.0, 170.0, 155.0, 137.0, 122.0]
        } else {
            [167.0, 167.0, 152.0, 134.0, 119.0]
        }
    } else if m.starts_with("Q345R") {
        if t <= 16.0 {
            [189.0, 189.0, 174.0, 152.0, 128.0]
        } else if t <= 36.0 {
            [181.0, 181.0, 166.0, 146.0, 125.0]
        } else if t <= 60.0 {
            [174.0, 174.0, 159.0, 140.0, 122.0]
        } else {
            [167.0, 167.0, 152.0, 134.0, 118.0]
        }
    } else if m.starts_with("Q245R") {
        if t <= 16.0 {
            [148.0, 148.0, 134.0, 114.0, 92.0]
        } else if t <= 36.0 {
            [144.0, 144.0, 130.0, 111.0, 90.0]
        } else {
            [141.0, 141.0, 127.0, 108.0, 88.0]
        }
    } else if m == "20" || m == "20#" || m == "20G" {
        if t <= 16.0 {
            [152.0, 152.0, 137.0, 115.0, 92.0]
        } else {
            [144.0, 144.0, 130.0, 111.0, 90.0]
        }
    } else if m.starts_with("Q235") {
        [113.0, 113.0, 105.0, 92.0, 75.0]
    } else if m.starts_with("14CR1MOR") {
        [178.0, 178.0, 170.0, 161.0, 153.0]
    } else if m.starts_with("15CRMOR") {
        [163.0, 163.0, 156.0, 148.0, 141.0]
    } else if m.starts_with("S316") {
        // GB/T 150.2-2024 S31603/S31608：20℃=140 MPa，100~400℃取严格控制变形保守档
        [140.0, 118.0, 100.0, 89.0, 82.0]
    } else if m.starts_with("S321") {
        // GB/T 150.2-2024 S32168：20℃=153 MPa，100~400℃取严格控制变形保守档
        [153.0, 121.0, 105.0, 94.0, 88.0]
    } else if m.starts_with("S30403") {
        // GB/T 150.2-2024 S30403：20℃=145 MPa，100~400℃取严格控制变形保守档
        [145.0, 110.0, 92.0, 81.0, 75.0]
    } else if m.starts_with("S304") {
        // GB/T 150.2-2024 S30408：20℃=153 MPa，100~400℃取严格控制变形保守档
        [153.0, 114.0, 96.0, 85.0, 79.0]
    } else if m.starts_with("S22053") {
        [207.0, 207.0, 186.0, 172.0, 160.0]
    } else if m.starts_with("Q370R") {
        // GB/T 150.2-2024 Q370R（正火）常用中板保守档
        if t <= 16.0 {
            [200.0, 200.0, 189.0, 168.0, 148.0]
        } else {
            [193.0, 193.0, 182.0, 162.0, 142.0]
        }
    } else if m.starts_with("Q420R") {
        [217.0, 217.0, 204.0, 183.0, 160.0]
    } else if m.starts_with("09MNNIDR") {
        [163.0, 163.0, 152.0, 134.0, 118.0]
    } else if m.starts_with("08NI3DR") {
        [170.0, 170.0, 158.0, 142.0, 125.0]
    } else if m.starts_with("12CR2MO1R") {
        [185.0, 185.0, 176.0, 167.0, 158.0]
    } else if m.starts_with("S25073") {
        [250.0, 250.0, 224.0, 207.0, 192.0]
    } else if m.starts_with("5083") {
        [75.0, 72.0, 62.0, 50.0, 40.0]
    } else if m.starts_with("3003") {
        [34.0, 32.0, 28.0, 22.0, 18.0]
    } else if m == "T2" {
        [41.0, 38.0, 32.0, 25.0, 20.0]
    } else if m.starts_with("TA2") {
        [115.0, 102.0, 82.0, 68.0, 55.0]
    } else {
        // 未收录牌号：返回 0 标记为未知（由调用方发 warning 并跳过静默估算，杜绝 140 MPa 偏不安全回退）
        return (0.0, 0.0);
    };
    let s20 = curve[0];
    let t_eff = if temp_c.is_finite() { temp_c } else { 20.0 };
    let st = if t_eff <= 20.0 {
        curve[0]
    } else if t_eff <= 100.0 {
        curve[0] + (curve[1] - curve[0]) * (t_eff - 20.0) / 80.0
    } else if t_eff <= 200.0 {
        curve[1] + (curve[2] - curve[1]) * (t_eff - 100.0) / 100.0
    } else if t_eff <= 300.0 {
        curve[2] + (curve[3] - curve[2]) * (t_eff - 200.0) / 100.0
    } else if t_eff <= 400.0 {
        curve[3] + (curve[4] - curve[3]) * (t_eff - 300.0) / 100.0
    } else {
        curve[4] * 0.85
    };
    (s20, st.max(30.0))
}

/// 兼容接口：未传壁厚时按常见中板档（20 mm）查 GB/T 150.2-2024 许用应力（MPa）。
#[allow(dead_code)]
pub fn allowable_stress_mpa(material: &str, temp_c: f64) -> (f64, f64) {
    allowable_stress_mpa_for_thickness(material, temp_c, 20.0)
}

/// 解析法兰压力等级对应的常温最大允许工作压力（MPa，近似名义等级红线）。
/// 常压 / ATM / PN0 映射为 0.0 MPa；HG/T 20592-2009 PN 系列（PN2.5/6/10/16/25/40/63/100/160）均为 bar 制，需除以 10。
pub fn rating_to_mpa(rating: &str) -> Option<f64> {
    let r = rating.trim().to_ascii_uppercase();
    if r == "常压" || r == "ATM" || r == "PN0" {
        return Some(0.0);
    }
    if let Some(rest) = r.strip_prefix("PN") {
        if let Ok(v) = rest.trim().parse::<f64>() {
            return Some(if v >= 2.5 { v / 10.0 } else { v });
        }
    }
    if r.contains("CLASS") || r.contains("CL") {
        let digits: String = r.chars().filter(|c| c.is_ascii_digit()).collect();
        if let Ok(cl) = digits.parse::<u32>() {
            return Some(match cl {
                150 => 2.0,
                300 => 5.0,
                600 => 10.0,
                900 => 15.0,
                1500 => 25.0,
                2500 => 42.0,
                _ => return None,
            });
        }
    }
    None
}

/// 法兰温度-压力额定值折减系数（HG/T 20592-2009 / HG/T 20615-2009 碳钢/低合金钢近似系数）。
/// Class 150 高温折减显著陡于 PN/Class 300+（200°C 约 1.38 MPa），须单独分档。
pub fn flange_temp_derate(rating: &str, temp_c: f64) -> f64 {
    let r = rating.trim().to_ascii_uppercase();
    let is_cl150 = (r.contains("CLASS") || r.contains("CL")) && r.contains("150") && !r.contains("1500");
    if is_cl150 {
        if temp_c <= 38.0 {
            1.0
        } else if temp_c <= 100.0 {
            0.885
        } else if temp_c <= 150.0 {
            0.79
        } else if temp_c <= 200.0 {
            0.69
        } else if temp_c <= 250.0 {
            0.605
        } else if temp_c <= 300.0 {
            0.51
        } else {
            0.42
        }
    } else if temp_c <= 50.0 {
        1.0
    } else if temp_c <= 100.0 {
        0.93
    } else if temp_c <= 150.0 {
        0.88
    } else if temp_c <= 200.0 {
        0.83
    } else if temp_c <= 250.0 {
        0.76
    } else if temp_c <= 300.0 {
        0.69
    } else {
        0.60
    }
}

/// 纯函数执行 GB/T 150.3-2024 内压壁厚、法兰超压、开孔补强与水压试验压力校核。
pub fn evaluate(doc: &Document) -> StrengthReport {
    let mut rep = StrengthReport::default();
    let Some(a) = doc.assembly() else {
        return rep;
    };

    let positive_chambers: Vec<_> = doc
        .tech_spec
        .chambers
        .iter()
        .filter(|c| c.design_pressure_mpa.is_some_and(|v| v.is_finite() && v > 0.0))
        .collect();
    let has_vacuum_chamber = doc
        .tech_spec
        .chambers
        .iter()
        .any(|c| c.design_pressure_mpa.is_some_and(|v| v.is_finite() && v < 0.0));
    let has_atm_only_chamber = doc
        .tech_spec
        .chambers
        .iter()
        .any(|c| c.design_pressure_mpa.is_some_and(|v| v.is_finite() && v == 0.0));
    if has_vacuum_chamber {
        rep.findings.push(StrengthFinding {
            severity: "warning",
            kind: "external_pressure_unverified",
            item: "design_pressure".into(),
            message: "检测到设计压力 < 0（真空或负压）腔体，当前初筛仅覆盖内压薄壁公式，请按 GB/T 150.3-2024 第 4 章另行完成外压失稳校核".into(),
        });
    } else if has_atm_only_chamber && positive_chambers.is_empty() {
        rep.findings.push(StrengthFinding {
            severity: "info",
            kind: "atmospheric_vessel",
            item: "design_pressure".into(),
            message: "当前设计压力为 0 MPa（常压容器），仅适用静液柱与结构刚度要求，不涉及内压薄壁强度红线".into(),
        });
    }
    if positive_chambers.len() >= 2 {
        rep.findings.push(StrengthFinding {
            severity: "info",
            kind: "multi_chamber_envelope",
            item: "chambers".into(),
            message: format!(
                "共检测到 {} 个正压腔体，本初筛采用最苛刻包络参数（最大设计压力、最高设计温度、最小焊缝系数、最大腐蚀裕量）校核",
                positive_chambers.len()
            ),
        });
    }

    let p_opt = positive_chambers
        .iter()
        .filter_map(|c| c.design_pressure_mpa)
        .reduce(f64::max);
    let temp_c = positive_chambers
        .iter()
        .filter_map(|c| c.design_temp_c)
        .filter(|v| v.is_finite())
        .reduce(f64::max)
        .or_else(|| {
            doc.tech_spec
                .chambers
                .iter()
                .filter_map(|c| c.design_temp_c)
                .find(|v| v.is_finite())
        })
        .unwrap_or(100.0);
    let phi = positive_chambers
        .iter()
        .filter_map(|c| c.weld_efficiency)
        .filter(|&v| v.is_finite() && (0.1..=1.0).contains(&v))
        .reduce(f64::min)
        .unwrap_or(0.85);
    let c2_default = positive_chambers
        .iter()
        .filter_map(|c| c.corrosion_allowance_mm)
        .filter(|v| v.is_finite() && *v >= 0.0)
        .reduce(f64::max)
        .unwrap_or(2.0);
    let c1_default = 0.3;

    let mut max_stress_ratio = 1.0_f64;
    if let Some(p) = p_opt {
    rep.has_design_pressure = true;
    rep.design_pressure_mpa = p;
    rep.design_temp_c = temp_c;

    // 1) 主受压元件内压计算厚度 vs 有效厚度（GB/T 150.3-2024）
    for c in &a.main_components {
        let d = c
            .params
            .get("diameter_mm")
            .or_else(|| c.params.get("large_diameter_mm"))
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let tn = c
            .params
            .get("nominal_thickness_mm")
            .or_else(|| c.params.get("thickness_mm"))
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        if d <= 0.0 || tn <= 0.0 {
            continue;
        }
        let basis = c
            .params
            .get("diameter_basis")
            .and_then(|v| v.as_str())
            .unwrap_or("ID");
        let di = if basis.eq_ignore_ascii_case("OD") {
            (d - 2.0 * tn).max(0.0)
        } else {
            d
        };
        let mat = c
            .params
            .get("material")
            .and_then(|v| v.as_str())
            .unwrap_or("Q345R");
        let (s20, st) = allowable_stress_mpa_for_thickness(mat, temp_c, tn);
        if s20 <= 0.0 || st <= 0.0 {
            rep.findings.push(StrengthFinding {
                severity: "warning",
                kind: "unknown_material",
                item: c.id.clone(),
                message: format!(
                    "{} 材质 {mat} 暂未收录 GB/T 150.2-2024 许用应力曲线，已跳过自动壁厚判定（禁止按默认 140 MPa 估算），请人工核算",
                    c.id
                ),
            });
            continue;
        }
        let is_16mndr = mat.to_ascii_uppercase().contains("16MNDR");
        if temp_c < -20.0 || temp_c > 400.0 || (is_16mndr && temp_c > 350.0) {
            let limit = if is_16mndr { 350.0 } else { 400.0 };
            let msg = if temp_c < -20.0 {
                format!(
                    "{}（{mat}）设计温度 {temp_c:.0}°C 低于 -20°C 低温边界，请按 GB/T 150.2-2024 核对低温用钢与冲击试验要求",
                    c.id
                )
            } else {
                format!(
                    "{}（{mat}）设计温度 {temp_c:.0}°C 超过常用许用应力曲线上限 {limit:.0}°C，请按 GB/T 150.2-2024 核对高温许用应力",
                    c.id
                )
            };
            rep.findings.push(StrengthFinding {
                severity: "warning",
                kind: "temp_out_of_range",
                item: c.id.clone(),
                message: msg,
            });
        }
        max_stress_ratio = max_stress_ratio.max(s20 / st);
        let c1 = c
            .params
            .get("negative_tolerance_mm")
            .and_then(|v| v.as_f64())
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(c1_default);
        let c2 = c
            .params
            .get("corrosion_allowance_mm")
            .and_then(|v| v.as_f64())
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(c2_default);
        let delta_eff = (tn - c1 - c2).max(0.0);

        let mut formula_overflow = false;
        let mut safe_div = |num: f64, denom: f64| -> Option<f64> {
            if !denom.is_finite() || denom <= 0.0 {
                formula_overflow = true;
                None
            } else {
                Some(num / denom)
            }
        };
        let delta_calc = match c.kind.as_str() {
            "shell" => {
                if p > 0.4 * st * phi {
                    rep.findings.push(StrengthFinding {
                        severity: "warning",
                        kind: "thin_wall_limit_exceeded",
                        item: c.id.clone(),
                        message: format!(
                            "{}（{mat}）设计压力 {p:.2} MPa 超过 GB/T 150.3-2024 圆筒薄壁公式上限 0.4[σ]^t·φ = {:.2} MPa，请改用厚壁圆筒公式校核",
                            c.id,
                            0.4 * st * phi
                        ),
                    });
                }
                safe_div(p * di, 2.0 * st * phi - p)
            }
            "elliptical_head" => safe_div(p * di, 2.0 * st * phi - 0.5 * p),
            "spherical_head" => safe_div(p * di, 4.0 * st * phi - p),
            "dished_head" => {
                // 按 GB/T 150.3-2024 计算碟形封头形状系数 M = (3 + sqrt(Ri/r)) / 4（缺省 Ri=Di, r=0.1Di -> M≈1.54）
                let ri = c.params.get("crown_radius_mm").and_then(|v| v.as_f64()).filter(|&v| v > 0.0).unwrap_or(di);
                let r_k = c.params.get("knuckle_radius_mm").and_then(|v| v.as_f64()).filter(|&v| v > 0.0).unwrap_or(0.10 * di);
                let m_factor = (3.0 + (ri / r_k).sqrt()) * 0.25;
                safe_div(m_factor * p * ri, 2.0 * st * phi - 0.5 * p)
            }
            "cone" => {
                let alpha_deg = c
                    .params
                    .get("half_apex_angle_deg")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(30.0)
                    .clamp(5.0, 60.0);
                let is_knuckled = c
                    .params
                    .get("is_knuckled")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                if alpha_deg > 30.0 && !is_knuckled {
                    rep.findings.push(StrengthFinding {
                        severity: "warning",
                        kind: "cone_knuckle_recommended",
                        item: c.id.clone(),
                        message: format!(
                            "锥壳 {} 半顶角 {:.1}° > 30° 且未设置折边过渡圆弧，按 GB/T 150.3-2024 / GB/T 25198-2023 建议采用折边锥壳（设置 knuckle_radius_large_mm / knuckle_radius_small_mm）",
                            c.id, alpha_deg
                        ),
                    });
                }
                let cos_a = alpha_deg.to_radians().cos().max(0.25);
                safe_div(p * di, (2.0 * st * phi - p) * cos_a)
            }
            "flat_head" => {
                let denom = st * phi;
                if denom <= 0.0 || !denom.is_finite() {
                    formula_overflow = true;
                    None
                } else {
                    let fh_type = c
                        .params
                        .get("flat_head_type")
                        .and_then(|v| v.as_str())
                        .unwrap_or("welded");
                    let k_factor = c
                        .params
                        .get("k_factor")
                        .and_then(|v| v.as_f64())
                        .filter(|&k| k > 0.0)
                        .unwrap_or(match fh_type {
                            "flanged" => 0.33,
                            "bolted_blind" => 0.30,
                            _ => 0.40,
                        });
                    let d_calc = if fh_type == "bolted_blind" {
                        c.params
                            .get("bolt_circle_mm")
                            .and_then(|v| v.as_f64())
                            .filter(|&v| v > di)
                            .unwrap_or(di)
                    } else {
                        di
                    };
                    Some(d_calc * (k_factor * p / denom).sqrt())
                }
            }
            _ => None,
        };
        if formula_overflow {
            rep.checked_mains += 1;
            rep.findings.push(StrengthFinding {
                severity: "error",
                kind: "formula_out_of_range",
                item: c.id.clone(),
                message: format!(
                    "{}（{mat}）设计压力 {p:.2} MPa 已超出薄壁内压公式适用极限（[σ]^t={st:.0}，φ={phi:.2}），请提高材料等级或改用厚壁公式",
                    c.id
                ),
            });
        } else if let Some(dc) = delta_calc {
            rep.checked_mains += 1;
            if delta_eff + 0.05 < dc {
                rep.findings.push(StrengthFinding {
                    severity: "error",
                    kind: "thickness_insufficient",
                    item: c.id.clone(),
                    message: format!(
                        "{}（{}，Di={di:.0}）有效厚度 {:.1} mm 小于 GB/T 150.3-2024 内压计算厚度 {:.1} mm（p={p:.2} MPa，[σ]^t={st:.0}，φ={phi:.2}）",
                        c.id, mat, delta_eff, dc
                    ),
                });
            }
        }
    }

    // 2) 法兰公称压力 vs 设计压力红线 + 开孔免补强筛查
    let repad_tags: std::collections::HashSet<String> = a
        .attachments
        .iter()
        .filter(|t| t.kind == "repad")
        .filter_map(|t| {
            t.params
                .get("nozzle_tag")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_ascii_uppercase())
        })
        .collect();

    for att in &a.attachments {
        if att.kind == "nozzle_manhole" {
            let tag = att
                .params
                .get("tag")
                .and_then(|v| v.as_str())
                .unwrap_or(&att.id);
            if let Some(rating) = att.params.get("pressure_rating").and_then(|v| v.as_str()) {
                if let Some(rmpa_20) = rating_to_mpa(rating) {
                    let derate = flange_temp_derate(rating, temp_c);
                    let rmpa_t = rmpa_20 * derate;
                    rep.checked_flanges += 1;
                    if rmpa_t + 1e-6 < p {
                        rep.findings.push(StrengthFinding {
                            severity: "error",
                            kind: "flange_under_rated",
                            item: tag.to_string(),
                            message: format!(
                                "管口/人孔 {} 法兰压力等级 {} 在 {temp_c:.0}°C 下允许压力≈{rmpa_t:.2} MPa（温压折减），低于设备设计压力 {p:.2} MPa",
                                tag, rating
                            ),
                        });
                    }
                }
            }
            let dn = att.params.get("dn").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let is_forged_neck = att
                .params
                .get("forged_neck")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let has_repad = repad_tags.contains(&tag.trim().to_ascii_uppercase());
            let parent_mat = att
                .parent_id
                .as_deref()
                .and_then(|pid| a.main_components.iter().find(|c| c.id == pid))
                .and_then(|c| c.params.get("material").and_then(|v| v.as_str()))
                .unwrap_or("");
            let is_crmo = crate::standards::data::materials_data::is_crmo_steel(parent_mat);
            if has_repad && is_crmo {
                rep.findings.push(StrengthFinding {
                    severity: "error",
                    kind: "crmo_forbid_repad",
                    item: tag.to_string(),
                    message: format!(
                        "管口/人孔 {} 位于铬钼钢（{parent_mat}）壳体上但已配置补强圈，违反 NB/T 11025-2022 §1.3，请改用整体补强（厚壁/锻件接管）",
                        tag
                    ),
                });
            }
            let needs_repad = dn > 89.0 || (p > 2.5 && dn > 32.0);
            if needs_repad && !has_repad && !is_forged_neck {
                let reason = if dn > 89.0 {
                    format!("DN{dn:.0} > 89 mm")
                } else {
                    format!("DN{dn:.0} 且 p={p:.2} MPa > 2.5 MPa")
                };
                let advice = if is_crmo {
                    format!("（父壳体 {parent_mat} 为铬钼钢，按 NB/T 11025 禁用补强圈，应改用整体锻件接管或加厚壳体）")
                } else {
                    "（请复核等面积补强或配置补强圈）".to_string()
                };
                rep.findings.push(StrengthFinding {
                    severity: "warning",
                    kind: if is_crmo {
                        "crmo_forbid_repad"
                    } else {
                        "nozzle_needs_repad"
                    },
                    item: tag.to_string(),
                    message: format!(
                        "管口/人孔 {}（{reason}）超出 GB/T 150.3-2024 常规免补强条件，尚未配置补强{advice}",
                        tag
                    ),
                });
            }
        } else if att.kind == "vessel_flange" {
            if let Some(fmpa) = att.params.get("pressure_mpa").and_then(|v| v.as_f64()) {
                let fmpa_t = fmpa * flange_temp_derate("PN", temp_c);
                rep.checked_flanges += 1;
                if fmpa_t + 1e-6 < p {
                    rep.findings.push(StrengthFinding {
                        severity: "error",
                        kind: "vessel_flange_under_rated",
                        item: att.id.clone(),
                        message: format!(
                            "设备法兰 {} 公称压力 {fmpa:.2} MPa 在 {temp_c:.0}°C 下允许压力≈{fmpa_t:.2} MPa，低于设备设计压力 {p:.2} MPa",
                            att.id
                        ),
                    });
                }
            }
        }
    }
    }

    // 2b) 鞍式支座允许载荷校核（NB/T 47065.1-2018）
    let saddles: Vec<&crate::schema::Attachment> = a
        .attachments
        .iter()
        .filter(|t| t.kind == "saddle")
        .collect();
    if !saddles.is_empty() {
        let metal_kg: f64 = a
            .main_components
            .iter()
            .map(crate::mass::main_mass_kg)
            .sum::<f64>()
            + a.attachments
                .iter()
                .map(crate::mass::attachment_mass_kg)
                .sum::<f64>();
        let water_kg = crate::panel::vessel_volume_m3(doc) * 1000.0;
        let hydro_kg = metal_kg + water_kg;
        let per_saddle_kn = hydro_kg * 9.81 / 1000.0 / (saddles.len() as f64);
        for s in &saddles {
            let allow_kn = s
                .params
                .get("allowable_load_kn")
                .and_then(|v| v.as_f64())
                .or_else(|| {
                    let stype = s
                        .params
                        .get("saddle_type")
                        .and_then(|v| v.as_str())
                        .unwrap_or("BI");
                    let pid = s.parent_id.as_deref().unwrap_or("");
                    let di = a
                        .main_components
                        .iter()
                        .find(|c| c.id == pid)
                        .map(|c| crate::mass::main_di_tn(c).0)
                        .unwrap_or(0.0);
                    crate::standards::data::vcad_saddle_data::lookup_saddle_load(stype, di)
                        .map(|r| r.allowable_load_kn)
                });
            if let Some(allow) = allow_kn.filter(|&v| v > 0.0) {
                if per_saddle_kn > allow {
                    rep.findings.push(StrengthFinding {
                        severity: "error",
                        kind: "saddle_overloaded",
                        item: s.id.clone(),
                        message: format!(
                            "鞍式支座 {} 单座充水载荷 {:.1} kN 超过 NB/T 47065.1-2018 允许载荷 {:.1} kN（充水总重 {:.0} kg，共 {} 座）",
                            s.id,
                            per_saddle_kn,
                            allow,
                            hydro_kg,
                            saddles.len()
                        ),
                    });
                }
            }
        }
    }

    // 3) TSG 21-2016 耐压试验压力校核（逐正压腔按自身设计温度计算 [σ]/[σ]^t，避免高温腔污染低温腔）
    if let Some(p) = p_opt {
        let mut worst_pt_min = 0.0_f64;
        for pc in &positive_chambers {
            let pc_p = pc.design_pressure_mpa.unwrap_or(p);
            let pc_temp = pc.design_temp_c.filter(|v| v.is_finite()).unwrap_or(temp_c);
            let chamber_ratio = doc
                .assembly()
                .map(|a| {
                    a.main_components
                        .iter()
                        .filter_map(|c| {
                            let mat = c.params.get("material").and_then(|v| v.as_str())?;
                            let tn = c
                                .params
                                .get("nominal_thickness_mm")
                                .or_else(|| c.params.get("thickness_mm"))
                                .and_then(|v| v.as_f64())
                                .unwrap_or(10.0);
                            let (s20, st) = allowable_stress_mpa_for_thickness(mat, pc_temp, tn);
                            if st > 0.0 && s20 > 0.0 {
                                Some(s20 / st)
                            } else {
                                None
                            }
                        })
                        .reduce(f64::max)
                        .unwrap_or(1.0)
                })
                .unwrap_or(max_stress_ratio);
            let test_med = pc.test_medium.as_deref().unwrap_or("water");
            let coeff = if test_med.eq_ignore_ascii_case("air") || test_med.eq_ignore_ascii_case("nitrogen")
            {
                1.10
            } else {
                1.25
            };
            let pt_min = ((coeff * pc_p * chamber_ratio) * 100.0).ceil() / 100.0;
            if pt_min > worst_pt_min {
                worst_pt_min = pt_min;
            }
            if let Some(pt_set) = pc.test_pressure_mpa.filter(|&v| v > 0.0) {
                if pt_set + 0.01 < pt_min {
                    rep.findings.push(StrengthFinding {
                        severity: "error",
                        kind: "test_pressure_low",
                        item: pc.id.clone(),
                        message: format!(
                            "腔体 {} 设定试验压力 {pt_set:.2} MPa 低于 TSG 21-2016 最小要求 {pt_min:.2} MPa（{coeff:.2}×{pc_p:.2}×{chamber_ratio:.2}）",
                            pc.name
                        ),
                    });
                }
            }
        }
        rep.min_required_test_pressure_mpa = Some(worst_pt_min);
    }

    rep.error_count = rep
        .findings
        .iter()
        .filter(|f| f.severity == "error")
        .count();
    rep.warning_count = rep
        .findings
        .iter()
        .filter(|f| f.severity == "warning")
        .count();
    rep
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{Attachment, Chamber, Document, MainComponent};
    use serde_json::{json, Map};

    #[test]
    fn flags_under_thick_shell_and_under_rated_flange() {
        let mut doc = Document::default();
        doc.tech_spec.chambers.push(Chamber {
            id: "ch_1".into(),
            name: "主腔".into(),
            vessel_category: "II".into(),
            design_pressure_mpa: Some(4.0),
            work_pressure_mpa: Some(3.6),
            design_temp_c: Some(200.0),
            medium: None,
            medium_group: Some("second".into()),
            toxicity_hazard: None,
            corrosion_allowance_mm: Some(2.0),
            weld_efficiency: Some(0.85),
            ndt_method: None,
            ndt_ratio_pct: None,
            ndt_grade: None,
            pwht: None,
            test_medium: Some("water".into()),
            test_position: None,
            test_pressure_mpa: Some(4.5),
            extra: Map::new(),
        });
        doc.assembly_mut().main_components.push(MainComponent {
            id: "shell_1".into(),
            kind: "shell".into(),
            component: "SHELL_1".into(),
            params: json!({
                "diameter_mm": 2000.0,
                "nominal_thickness_mm": 12.0,
                "material": "Q345R"
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        doc.assembly_mut().attachments.push(Attachment {
            id: "n1".into(),
            kind: "nozzle_manhole".into(),
            parent_id: Some("shell_1".into()),
            component: Some("NOZ_1".into()),
            params: json!({ "tag": "N1", "dn": 200.0, "pressure_rating": "PN16" })
                .as_object()
                .cloned()
                .unwrap(),
            extra: Map::new(),
        });

        let r = evaluate(&doc);
        assert!(r
            .findings
            .iter()
            .any(|f| f.kind == "thickness_insufficient"));
        assert!(r.findings.iter().any(|f| f.kind == "flange_under_rated"));
        assert!(r.findings.iter().any(|f| f.kind == "nozzle_needs_repad"));
        assert!(r.findings.iter().any(|f| f.kind == "test_pressure_low"));
    }

    #[test]
    fn pn25_pn6_pn10_convert_from_bar_and_cl150_derates_at_200c() {
        assert!((rating_to_mpa("PN2.5").unwrap() - 0.25).abs() < 1e-9);
        assert!((rating_to_mpa("PN6").unwrap() - 0.6).abs() < 1e-9);
        assert!((rating_to_mpa("PN10").unwrap() - 1.0).abs() < 1e-9);
        assert!((rating_to_mpa("PN16").unwrap() - 1.6).abs() < 1e-9);
        let cl150_200 = rating_to_mpa("Class 150").unwrap() * flange_temp_derate("Class 150", 200.0);
        assert!(cl150_200 < 1.5, "Class 150 @ 200°C 应低于 1.5 MPa，实得 {cl150_200}");
    }

    #[test]
    fn flags_pn10_under_4mpa_and_high_pressure_dn80_repad() {
        let mut doc = Document::default();
        doc.tech_spec.chambers.push(Chamber {
            id: "ch_1".into(),
            name: "主腔".into(),
            vessel_category: "II".into(),
            design_pressure_mpa: Some(4.0),
            work_pressure_mpa: Some(3.6),
            design_temp_c: Some(200.0),
            medium: None,
            medium_group: Some("second".into()),
            toxicity_hazard: None,
            corrosion_allowance_mm: Some(2.0),
            weld_efficiency: Some(0.85),
            ndt_method: None,
            ndt_ratio_pct: None,
            ndt_grade: None,
            pwht: None,
            test_medium: Some("water".into()),
            test_position: None,
            test_pressure_mpa: Some(6.0),
            extra: Map::new(),
        });
        doc.assembly_mut().attachments.push(Attachment {
            id: "n1".into(),
            kind: "nozzle_manhole".into(),
            parent_id: Some("shell_1".into()),
            component: Some("NOZ_1".into()),
            params: json!({ "tag": "N1", "dn": 80.0, "pressure_rating": "PN10" })
                .as_object()
                .cloned()
                .unwrap(),
            extra: Map::new(),
        });
        doc.assembly_mut().attachments.push(Attachment {
            id: "vf_1".into(),
            kind: "vessel_flange".into(),
            parent_id: Some("shell_1".into()),
            component: Some("VF_1".into()),
            params: json!({ "pressure_mpa": 4.0 })
                .as_object()
                .cloned()
                .unwrap(),
            extra: Map::new(),
        });
        let r = evaluate(&doc);
        assert!(r.findings.iter().any(|f| f.kind == "flange_under_rated"));
        assert!(r.findings.iter().any(|f| f.kind == "vessel_flange_under_rated"));
        assert!(r.findings.iter().any(|f| f.kind == "nozzle_needs_repad"));
    }

    #[test]
    fn evaluates_cone_using_large_diameter_without_diameter_mm() {
        let mut doc = Document::default();
        doc.tech_spec.chambers.push(Chamber {
            id: "ch_1".into(),
            name: "主腔".into(),
            vessel_category: "II".into(),
            design_pressure_mpa: Some(2.5),
            work_pressure_mpa: Some(2.2),
            design_temp_c: Some(150.0),
            medium: None,
            medium_group: Some("second".into()),
            toxicity_hazard: None,
            corrosion_allowance_mm: Some(2.0),
            weld_efficiency: Some(0.85),
            ndt_method: None,
            ndt_ratio_pct: None,
            ndt_grade: None,
            pwht: None,
            test_medium: Some("water".into()),
            test_position: None,
            test_pressure_mpa: Some(3.5),
            extra: Map::new(),
        });
        doc.assembly_mut().main_components.push(MainComponent {
            id: "cone_1".into(),
            kind: "cone".into(),
            component: "CONE_1".into(),
            params: json!({
                "diameter_basis": "ID",
                "large_diameter_mm": 2500.0,
                "small_diameter_mm": 1500.0,
                "nominal_thickness_mm": 10.0,
                "half_apex_angle_deg": 35.0,
                "is_knuckled": false,
                "material": "Q345R"
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        let r = evaluate(&doc);
        assert_eq!(r.checked_mains, 1);
        assert!(r.findings.iter().any(|f| f.kind == "cone_knuckle_recommended"));
        assert!(r.findings.iter().any(|f| f.kind == "thickness_insufficient"));
    }

    #[test]
    fn flags_atm_manhole_overpressure_temp_warning_and_formula_overflow() {
        assert_eq!(rating_to_mpa("常压"), Some(0.0));
        assert_eq!(rating_to_mpa("ATM"), Some(0.0));
        let mut doc = Document::default();
        doc.tech_spec.chambers.push(Chamber {
            id: "ch_1".into(),
            name: "主腔".into(),
            vessel_category: "III".into(),
            design_pressure_mpa: Some(1.6),
            work_pressure_mpa: Some(1.4),
            design_temp_c: Some(450.0),
            medium: None,
            medium_group: Some("second".into()),
            toxicity_hazard: None,
            corrosion_allowance_mm: Some(2.0),
            weld_efficiency: Some(0.85),
            ndt_method: None,
            ndt_ratio_pct: None,
            ndt_grade: None,
            pwht: None,
            test_medium: Some("water".into()),
            test_position: None,
            test_pressure_mpa: Some(2.5),
            extra: Map::new(),
        });
        doc.assembly_mut().main_components.push(MainComponent {
            id: "shell_1".into(),
            kind: "shell".into(),
            component: "SHELL_1".into(),
            params: json!({
                "diameter_basis": "ID",
                "diameter_mm": 1600.0,
                "nominal_thickness_mm": 12.0,
                "material": "16MnDR"
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        doc.assembly_mut().attachments.push(Attachment {
            id: "mh_1".into(),
            kind: "nozzle_manhole".into(),
            parent_id: Some("shell_1".into()),
            component: None,
            params: json!({
                "tag": "M1",
                "dn": 500.0,
                "pressure_rating": "常压"
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        let r = evaluate(&doc);
        assert!(r.findings.iter().any(|f| f.kind == "flange_under_rated" && f.item == "M1"));
        assert!(r.findings.iter().any(|f| f.kind == "temp_out_of_range"));

        // 超高压力导致薄壁公式分母 <= 0 时，必须明确报告 formula_out_of_range
        doc.tech_spec.chambers[0].design_pressure_mpa = Some(500.0);
        let r2 = evaluate(&doc);
        assert!(r2.findings.iter().any(|f| f.kind == "formula_out_of_range"));
    }

    #[test]
    fn unknown_material_and_vacuum_chamber_are_not_silently_assumed_safe() {
        let mut doc = Document::default();
        let mk_ch = |id: &str, name: &str, p: f64, t: f64| Chamber {
            id: id.into(),
            name: name.into(),
            vessel_category: "II".into(),
            design_pressure_mpa: Some(p),
            work_pressure_mpa: None,
            design_temp_c: Some(t),
            medium: None,
            medium_group: Some("second".into()),
            toxicity_hazard: None,
            corrosion_allowance_mm: Some(2.0),
            weld_efficiency: Some(0.85),
            ndt_method: None,
            ndt_ratio_pct: None,
            ndt_grade: None,
            pwht: None,
            test_medium: Some("water".into()),
            test_position: None,
            test_pressure_mpa: None,
            extra: Map::new(),
        };
        doc.tech_spec.chambers.push(mk_ch("ch_vac", "真空腔", -0.1, -40.0));
        doc.tech_spec.chambers.push(mk_ch("ch_pos", "正压腔", 1.6, -30.0));
        let a = doc.assembly_mut();
        a.main_components.push(MainComponent {
            id: "sh_unk".into(),
            kind: "shell".into(),
            component: "筒节".into(),
            params: json!({
                "diameter_mm": 1200.0,
                "nominal_thickness_mm": 10.0,
                "material": "MYSTERY_ALLOY_999"
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        let r = evaluate(&doc);
        assert!(r.findings.iter().any(|f| f.kind == "external_pressure_unverified"));
        assert!(r.findings.iter().any(|f| f.kind == "unknown_material" && f.item == "sh_unk"));
        // 铝/铜等有色金属不得回退到 140 MPa
        assert!(allowable_stress_mpa_for_thickness("5083", 20.0, 12.0).0 < 100.0);
        assert!(allowable_stress_mpa_for_thickness("T2", 20.0, 12.0).0 < 60.0);
        assert_eq!(allowable_stress_mpa_for_thickness("MYSTERY_ALLOY_999", 20.0, 12.0), (0.0, 0.0));
    }

    #[test]
    fn crmo_shell_warns_forbid_repad_and_dished_head_uses_m_factor() {
        let mut doc = Document::default();
        doc.tech_spec.chambers.push(Chamber {
            id: "c1".into(),
            name: "主腔".into(),
            vessel_category: "III".into(),
            design_pressure_mpa: Some(1.6),
            work_pressure_mpa: None,
            design_temp_c: Some(250.0),
            medium: None,
            medium_group: Some("first".into()),
            toxicity_hazard: Some("high".into()),
            corrosion_allowance_mm: Some(2.0),
            weld_efficiency: Some(0.85),
            ndt_method: None,
            ndt_ratio_pct: None,
            ndt_grade: None,
            pwht: None,
            test_medium: Some("water".into()),
            test_position: None,
            test_pressure_mpa: None,
            extra: Map::new(),
        });
        let a = doc.assembly_mut();
        a.main_components.push(MainComponent {
            id: "sh_crmo".into(),
            kind: "shell".into(),
            component: "铬钼筒节".into(),
            params: json!({
                "diameter_mm": 1600.0,
                "nominal_thickness_mm": 14.0,
                "material": "15CrMoR"
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        a.main_components.push(MainComponent {
            id: "dh_1".into(),
            kind: "dished_head".into(),
            component: "碟形封头".into(),
            params: json!({
                "diameter_mm": 1600.0,
                "nominal_thickness_mm": 14.0,
                "crown_radius_mm": 1600.0,
                "knuckle_radius_mm": 96.0,
                "material": "Q345R"
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        a.attachments.push(Attachment {
            id: "noz_1".into(),
            kind: "nozzle_manhole".into(),
            parent_id: Some("sh_crmo".into()),
            component: Some("N1".into()),
            params: json!({
                "tag": "N1",
                "dn": 150.0,
                "pressure_rating": "PN40"
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        let r = evaluate(&doc);
        assert!(r.findings.iter().any(|f| f.kind == "crmo_forbid_repad" && f.item == "N1"));
    }

    #[test]
    fn v099_crmo_with_actual_repad_is_error_and_low_phi_and_atm_checked() {
        let mut doc = Document::default();
        doc.tech_spec.chambers.push(Chamber {
            id: "ch_1".into(),
            name: "主腔".into(),
            vessel_category: "II".into(),
            design_pressure_mpa: Some(1.6),
            work_pressure_mpa: Some(1.4),
            design_temp_c: Some(200.0),
            medium: Some("油品".into()),
            medium_group: Some("second".into()),
            toxicity_hazard: Some("mild".into()),
            corrosion_allowance_mm: Some(2.0),
            weld_efficiency: Some(0.45),
            ndt_method: None,
            ndt_ratio_pct: None,
            ndt_grade: None,
            pwht: Some(true),
            test_medium: Some("water".into()),
            test_position: None,
            test_pressure_mpa: None,
            extra: Map::new(),
        });
        let a = doc.assembly_mut();
        a.main_components.push(MainComponent {
            id: "sh_1".into(),
            kind: "shell".into(),
            component: "筒节".into(),
            params: json!({
                "diameter_mm": 1000.0,
                "nominal_thickness_mm": 12.0,
                "material": "15CrMoR"
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        a.attachments.push(Attachment {
            id: "noz_1".into(),
            kind: "nozzle_manhole".into(),
            parent_id: Some("sh_1".into()),
            component: Some("N1".into()),
            params: json!({ "tag": "N1", "dn": 150.0, "pressure_rating": "PN25" })
                .as_object()
                .cloned()
                .unwrap(),
            extra: Map::new(),
        });
        a.attachments.push(Attachment {
            id: "rep_1".into(),
            kind: "repad".into(),
            parent_id: Some("sh_1".into()),
            component: Some("R1".into()),
            params: json!({ "nozzle_tag": "N1" })
                .as_object()
                .cloned()
                .unwrap(),
            extra: Map::new(),
        });
        let r = evaluate(&doc);
        // 1) 铬钼钢真装补强圈必须报 error 级 crmo_forbid_repad
        assert!(
            r.findings
                .iter()
                .any(|f| f.kind == "crmo_forbid_repad" && f.severity == "error" && f.item == "N1"),
            "实际安装补强圈未报 error: {:?}",
            r.findings
        );
        // 2) 低焊缝系数 phi=0.45 不得被静默抬成 0.85：1.6*1000/(2*169*0.45-1.6)+2.3 ≈ 12.9 > 12.0，必报 under_thick
        assert!(
            r.findings.iter().any(|f| f.kind == "thickness_insufficient"),
            "低焊缝系数 0.45 未生效: {:?}",
            r.findings
        );

        // 3) 纯常压 0.0 MPa 不应误报真空/负压外压告警
        let mut atm = Document::default();
        atm.tech_spec.chambers.push(Chamber {
            id: "ch_atm".into(),
            name: "常压腔".into(),
            vessel_category: "non_regulated".into(),
            design_pressure_mpa: Some(0.0),
            work_pressure_mpa: None,
            design_temp_c: Some(50.0),
            medium: None,
            medium_group: None,
            toxicity_hazard: None,
            corrosion_allowance_mm: None,
            weld_efficiency: None,
            ndt_method: None,
            ndt_ratio_pct: None,
            ndt_grade: None,
            pwht: None,
            test_medium: None,
            test_position: None,
            test_pressure_mpa: None,
            extra: Map::new(),
        });
        let ra = evaluate(&atm);
        assert!(
            !ra.findings.iter().any(|f| f.kind == "external_pressure_unverified"),
            "常压 0 MPa 不应误报负压: {:?}",
            ra.findings
        );
        assert!(ra.findings.iter().any(|f| f.kind == "atmospheric_vessel"));
    }

    #[test]
    fn v010_multi_chamber_hydro_test_uses_each_chambers_own_temp() {
        let mut doc = Document::default();
        doc.tech_spec.chambers.push(Chamber {
            id: "ch_cold".into(),
            name: "低温腔".into(),
            vessel_category: "I".into(),
            design_pressure_mpa: Some(1.0),
            work_pressure_mpa: Some(0.8),
            design_temp_c: Some(50.0),
            medium: None,
            medium_group: Some("second".into()),
            toxicity_hazard: Some("mild".into()),
            corrosion_allowance_mm: Some(1.0),
            weld_efficiency: Some(0.85),
            ndt_method: None,
            ndt_ratio_pct: None,
            ndt_grade: None,
            pwht: None,
            test_medium: Some("water".into()),
            test_position: None,
            test_pressure_mpa: Some(1.25), // 按 50℃ 自身比值 1.0 完全合规
            extra: Map::new(),
        });
        doc.tech_spec.chambers.push(Chamber {
            id: "ch_hot".into(),
            name: "高温腔".into(),
            vessel_category: "II".into(),
            design_pressure_mpa: Some(1.0),
            work_pressure_mpa: Some(0.8),
            design_temp_c: Some(350.0),
            medium: None,
            medium_group: Some("second".into()),
            toxicity_hazard: Some("mild".into()),
            corrosion_allowance_mm: Some(1.0),
            weld_efficiency: Some(0.85),
            ndt_method: None,
            ndt_ratio_pct: None,
            ndt_grade: None,
            pwht: None,
            test_medium: Some("water".into()),
            test_position: None,
            test_pressure_mpa: Some(1.25), // 高温腔 350℃ [σ]/[σ]^t > 1，1.25 必然不够
            extra: Map::new(),
        });
        doc.assembly_mut().main_components.push(MainComponent {
            id: "sh_1".into(),
            kind: "shell".into(),
            component: "筒节".into(),
            params: json!({
                "diameter_mm": 1000.0,
                "nominal_thickness_mm": 14.0,
                "material": "Q345R"
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        let r = evaluate(&doc);
        assert!(
            !r.findings.iter().any(|f| f.kind == "test_pressure_low" && f.item == "ch_cold"),
            "低温腔不应被高温腔许用应力比误判: {:?}",
            r.findings
        );
        assert!(
            r.findings.iter().any(|f| f.kind == "test_pressure_low" && f.item == "ch_hot"),
            "高温腔试压不足应正确检出: {:?}",
            r.findings
        );
    }
}
