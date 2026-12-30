//! 技术特性表（`pv-tech-spec`）与 TSG 21-2016 附件 A 图 A-1/A-2 容器类别自动推导。
//!
//! 设计约束（与规划 v1.6 §2.2/§4.1/§5.4 一致）：
//! - `chambers[]` 仅存于 `storage@0.1`，表单侧采用「腔体下拉切换 + 单腔标量字段」编辑，严禁暴露数组字段；
//! - 容器类别由插件按 TSG 21-2016 附件 A 图 A-1（第一组介质）/ 图 A-2（第二组介质）分界折线推导，
//!   严禁用单一 p·V 乘积阈值近似；坐标点落于分类线上按较高类别取（A1.3.5(1)）；
//! - 多腔容器逐腔划类、取最高类别作为整机类别；人工覆写必须填写非空 `vessel_category_override_reason`；
//! - 支持 `plugin.preview` 早退（预览模式下不写存储，仍返回实时分类结果）。

use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::panel;
use crate::schema::Chamber;
use crate::store;
use serde_json::{json, Map, Value};

/// TSG 21-2016 §1.3 适用范围下限：设计/工作压力 ≥ 0.1 MPa，容积 ≥ 0.03 m³。
pub const MIN_REGULATED_PRESSURE_MPA: f64 = 0.1;
pub const MIN_REGULATED_VOLUME_M3: f64 = 0.03;

/// 图 A-1（第一组介质）Ⅲ/Ⅱ 分界压力 p_b(V)（MPa）：线上及以上为第Ⅲ类（图 A-1 无Ⅰ类区）。
/// 折点取分界段精确交点：5 / 31.25 / 625 / 10⁴ m³。
pub fn chart_a1_boundary_iii_mpa(v_m3: f64) -> f64 {
    if v_m3 < 5.0 {
        10.0 // p = 10 水平段
    } else if v_m3 < 31.25 {
        50.0 / v_m3 // pV = 50 斜段
    } else if v_m3 < 625.0 {
        1.6 // p = 1.6 水平段
    } else if v_m3 < 10_000.0 {
        1000.0 / v_m3 // pV = 10³ 斜段
    } else {
        0.1 // p = 0.1 适用范围底线段
    }
}

/// 图 A-2（第二组介质）Ⅱ/Ⅲ 分界压力 p_b(V)（MPa）：线上及以上为第Ⅲ类。
/// 折点取分界段精确交点：50 / 312.5 / 3125 / 5×10⁴ m³。
pub fn chart_a2_boundary_iii_mpa(v_m3: f64) -> f64 {
    if v_m3 < 50.0 {
        10.0
    } else if v_m3 < 312.5 {
        500.0 / v_m3
    } else if v_m3 < 3125.0 {
        1.6
    } else if v_m3 < 50_000.0 {
        5000.0 / v_m3
    } else {
        0.1
    }
}

/// 图 A-2（第二组介质）Ⅰ/Ⅱ 分界压力 p_b(V)（MPa）：线上为第Ⅱ类（就高），线下为第Ⅰ类。
/// V ≥ 312.5 m³ 后 Ⅱ 类区收口，与 Ⅱ/Ⅲ 分界重合。
pub fn chart_a2_boundary_ii_mpa(v_m3: f64) -> f64 {
    if v_m3 < 3125.0 {
        1.6
    } else if v_m3 < 50_000.0 {
        5000.0 / v_m3
    } else {
        0.1
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tsg21Result {
    /// 存储规范码：`"I"` / `"II"` / `"III"` / `"non_regulated"`
    pub category: &'static str,
    /// 中文展示名：`"第Ⅰ类"` / `"第Ⅱ类"` / `"第Ⅲ类"` / `"非监检容器"`
    pub label: &'static str,
    pub regulated: bool,
    pub note: String,
}

pub fn category_label(cat: &str) -> &'static str {
    match cat.trim() {
        "I" | "Ⅰ" | "第Ⅰ类" => "第Ⅰ类",
        "II" | "Ⅱ" | "第Ⅱ类" => "第Ⅱ类",
        "III" | "Ⅲ" | "第Ⅲ类" => "第Ⅲ类",
        "non_regulated" | "非监检" | "非监检容器" => "非监检容器",
        _ => "未划类",
    }
}

pub fn category_rank(cat: &str) -> u8 {
    match cat.trim() {
        "I" | "Ⅰ" | "第Ⅰ类" => 1,
        "II" | "Ⅱ" | "第Ⅱ类" => 2,
        "III" | "Ⅲ" | "第Ⅲ类" => 3,
        _ => 0,
    }
}

fn rank_to_code(rank: u8) -> &'static str {
    match rank {
        1 => "I",
        2 => "II",
        3 => "III",
        _ => "",
    }
}

/// 按 TSG 21-2016 附件 A 图 A-1 / 图 A-2 推导单腔容器类别（含 A1.3.5(1) 压线就高）。
pub fn classify_tsg21(medium_group: &str, design_pressure_mpa: f64, volume_m3: f64) -> Tsg21Result {
    const EPS: f64 = 1e-9;
    if !design_pressure_mpa.is_finite() || !volume_m3.is_finite() || volume_m3 < 0.0 {
        return Tsg21Result {
            category: "non_regulated",
            label: "非监检容器",
            regulated: false,
            note: "设计压力或容积参数无效（非有限值或负容积），按非监检占位并请核对输入".into(),
        };
    }
    if design_pressure_mpa < 0.0 {
        return Tsg21Result {
            category: "non_regulated",
            label: "真空/外压待核",
            regulated: false,
            note: format!(
                "设计压力 {design_pressure_mpa:.2} MPa 为负压（真空/外压），不适用 TSG 21 图 A-1/A-2 内压划类，请按外压容器规范核定"
            ),
        };
    }
    let is_first = medium_group.trim().eq_ignore_ascii_case("first");
    let group_cn = if is_first {
        "第一组介质(图 A-1)"
    } else {
        "第二组介质(图 A-2)"
    };

    if design_pressure_mpa + EPS < MIN_REGULATED_PRESSURE_MPA
        || volume_m3 + EPS < MIN_REGULATED_VOLUME_M3
    {
        return Tsg21Result {
            category: "non_regulated",
            label: "非监检容器",
            regulated: false,
            note: format!(
                "{group_cn} · p={design_pressure_mpa:.2} MPa · V={volume_m3:.3} m³（低于 TSG 21-2016 §1.3 门槛 p≥0.1 MPa 且 V≥0.03 m³）"
            ),
        };
    }

    let (category, label) = if is_first {
        if design_pressure_mpa + EPS >= chart_a1_boundary_iii_mpa(volume_m3) {
            ("III", "第Ⅲ类")
        } else {
            ("II", "第Ⅱ类")
        }
    } else if design_pressure_mpa + EPS >= chart_a2_boundary_iii_mpa(volume_m3) {
        ("III", "第Ⅲ类")
    } else if design_pressure_mpa + EPS >= chart_a2_boundary_ii_mpa(volume_m3) {
        ("II", "第Ⅱ类")
    } else {
        ("I", "第Ⅰ类")
    };

    Tsg21Result {
        category,
        label,
        regulated: true,
        note: format!(
            "{group_cn} · p={design_pressure_mpa:.2} MPa · V={volume_m3:.3} m³ → {label}"
        ),
    }
}

/// 多腔容器取各腔最高类别（TSG 21-2016 A1.3.2）。
pub fn overall_category(chambers: &[Chamber]) -> String {
    let max_rank = chambers
        .iter()
        .map(|c| category_rank(&c.vessel_category))
        .max()
        .unwrap_or(0);
    rank_to_code(max_rank).to_string()
}

fn opt_str<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key)
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn opt_f64(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(|x| x.as_f64())
}

fn opt_u32(v: &Value, key: &str) -> Option<u32> {
    v.get(key).and_then(|x| x.as_u64()).map(|n| n as u32)
}

fn opt_bool(v: &Value, key: &str) -> Option<bool> {
    v.get(key).and_then(|x| x.as_bool())
}

fn next_chamber_id(chambers: &[Chamber]) -> String {
    let mut n = 1u32;
    loop {
        let cand = format!("ch_{n}");
        if !chambers.iter().any(|c| c.id == cand) {
            return cand;
        }
        n += 1;
    }
}

/// `pv-tech-spec` 命令入口：更新整机技术特性表与指定压力腔，并按 TSG 21-2016 推导容器类别。
pub fn update(params: &Value) -> Result<Value, PluginError> {
    let if_revision = match params.get("if_revision") {
        None | Some(Value::Null) => None,
        Some(v) => Some(
            v.as_u64()
                .ok_or_else(|| invalid("if_revision", "数据修订号必须是非负整数"))?,
        ),
    };

    let mut doc = store::open(if_revision)?;

    // 1) 更新整机级技术特性表字段（仅在传入非空时覆写，保留既有数据）
    if let Some(tag) = opt_str(params, "vessel_tag") {
        doc.tech_spec.vessel_tag = tag.to_string();
    }
    if let Some(name) = opt_str(params, "vessel_name") {
        doc.tech_spec.vessel_name = name.to_string();
    }
    if let Some(code) = opt_str(params, "design_code") {
        doc.tech_spec.design_code = code.to_string();
    }
    if let Some(life) = opt_u32(params, "design_life_years") {
        doc.tech_spec.design_life_years = Some(life);
    }
    if let Some(ins) = opt_f64(params, "insulation_thickness_mm") {
        if ins < 0.0 {
            return Err(invalid("insulation_thickness_mm", "保温层厚度不能为负"));
        }
        doc.tech_spec.insulation_thickness_mm = Some(ins);
    }
    if let Some(dwg) = opt_str(params, "drawing_no") {
        doc.tech_spec.drawing_no = Some(dwg.to_string());
    }
    if let Some(rev) = opt_str(params, "revision") {
        doc.tech_spec.revision = Some(rev.to_string());
    }

    // 2) 单腔体增改删（表单不暴露 chambers[] 数组）
    let action = opt_str(params, "chamber_action").unwrap_or("upsert");
    let raw_cid = opt_str(params, "chamber_id").unwrap_or("ch_1");
    let vessel_vol_m3 = panel::vessel_volume_m3(&doc);

    let (active_chamber_id, chamber_category, eff_volume_m3, cls_note) =
        if action.eq_ignore_ascii_case("delete") {
            let before = doc.tech_spec.chambers.len();
            doc.tech_spec.chambers.retain(|c| c.id != raw_cid);
            if doc.tech_spec.chambers.len() == before {
                return Err(invalid(
                    "chamber_id",
                    format!("未找到待删除的压力腔 {raw_cid}"),
                ));
            }
            (
                raw_cid.to_string(),
                String::new(),
                vessel_vol_m3,
                format!("已删除压力腔 {raw_cid}"),
            )
        } else {
            let target_id = if raw_cid.eq_ignore_ascii_case("new") {
                next_chamber_id(&doc.tech_spec.chambers)
            } else {
                raw_cid.to_string()
            };

            let idx = match doc
                .tech_spec
                .chambers
                .iter()
                .position(|c| c.id == target_id)
            {
                Some(i) => i,
                None => {
                    doc.tech_spec.chambers.push(Chamber {
                        id: target_id.clone(),
                        name: if target_id == "ch_1" {
                            "主腔".to_string()
                        } else {
                            target_id.clone()
                        },
                        vessel_category: String::new(),
                        design_pressure_mpa: None,
                        work_pressure_mpa: None,
                        design_temp_c: None,
                        medium: None,
                        medium_group: Some("second".to_string()),
                        toxicity_hazard: Some("mild".to_string()),
                        corrosion_allowance_mm: Some(2.0),
                        weld_efficiency: Some(0.85),
                        ndt_method: Some("RT".to_string()),
                        ndt_ratio_pct: Some(20.0),
                        ndt_grade: Some("III".to_string()),
                        pwht: Some(false),
                        test_medium: Some("water".to_string()),
                        test_position: Some("horizontal".to_string()),
                        test_pressure_mpa: None,
                        extra: Map::new(),
                    });
                    doc.tech_spec.chambers.len() - 1
                }
            };

            let ch = &mut doc.tech_spec.chambers[idx];
            if let Some(name) = opt_str(params, "chamber_name") {
                ch.name = name.to_string();
            }
            if let Some(p) = opt_f64(params, "design_pressure_mpa") {
                if !p.is_finite() || !(-0.1..=100.0).contains(&p) {
                    return Err(invalid(
                        "design_pressure_mpa",
                        "设计压力须在 -0.1 ~ 100 MPa 范围内（负值表示真空/外压）",
                    ));
                }
                ch.design_pressure_mpa = Some(p);
            }
            if let Some(p) = opt_f64(params, "work_pressure_mpa") {
                if !p.is_finite() || !(-0.1..=100.0).contains(&p) {
                    return Err(invalid(
                        "work_pressure_mpa",
                        "工作压力须在 -0.1 ~ 100 MPa 范围内",
                    ));
                }
                ch.work_pressure_mpa = Some(p);
            }
            if let Some(t) = opt_f64(params, "design_temp_c") {
                if !t.is_finite() {
                    return Err(invalid("design_temp_c", "设计温度必须为有限数"));
                }
                ch.design_temp_c = Some(t);
            }
            if let Some(m) = opt_str(params, "medium") {
                ch.medium = Some(m.to_string());
            }
            if let Some(mg) = opt_str(params, "medium_group") {
                if !matches!(mg, "first" | "second") {
                    return Err(invalid(
                        "medium_group",
                        "介质分组仅支持 first（第一组）或 second（第二组）",
                    ));
                }
                ch.medium_group = Some(mg.to_string());
            }
            if let Some(tox) = opt_str(params, "toxicity_hazard") {
                if !matches!(tox, "extreme" | "high" | "moderate" | "mild") {
                    return Err(invalid(
                        "toxicity_hazard",
                        "毒性危害程度仅支持 extreme / high / moderate / mild",
                    ));
                }
                ch.toxicity_hazard = Some(tox.to_string());
            }
            // TSG 21-2016 刚性规定：无论字段更新顺序如何，极度/高度危害介质一律锁定为第一组介质
            if matches!(ch.toxicity_hazard.as_deref(), Some("extreme" | "high")) {
                ch.medium_group = Some("first".to_string());
            }
            if let Some(ca) = opt_f64(params, "corrosion_allowance_mm") {
                if !ca.is_finite() || ca < 0.0 {
                    return Err(invalid("corrosion_allowance_mm", "腐蚀裕量必须为非负有限数"));
                }
                ch.corrosion_allowance_mm = Some(ca);
            }
            if let Some(phi) = opt_f64(params, "weld_efficiency") {
                if !(0.1..=1.0).contains(&phi) {
                    return Err(invalid(
                        "weld_efficiency",
                        "焊接接头系数 φ 应在 0.1 ~ 1.0 之间",
                    ));
                }
                ch.weld_efficiency = Some(phi);
            }
            if let Some(ndt) = opt_str(params, "ndt_method") {
                ch.ndt_method = Some(ndt.to_string());
            }
            if let Some(ratio) = opt_f64(params, "ndt_ratio_pct") {
                if !(0.0..=100.0).contains(&ratio) {
                    return Err(invalid("ndt_ratio_pct", "无损检测比例应在 0 ~ 100% 之间"));
                }
                ch.ndt_ratio_pct = Some(ratio);
            }
            if let Some(grade) = opt_str(params, "ndt_grade") {
                ch.ndt_grade = Some(grade.to_string());
            }
            if let Some(pwht) = opt_bool(params, "pwht") {
                ch.pwht = Some(pwht);
            }
            if let Some(sc) = opt_bool(params, "stress_corrosion") {
                ch.extra.insert("stress_corrosion".into(), serde_json::json!(sc));
            }
            if let Some(tm) = opt_str(params, "test_medium") {
                ch.test_medium = Some(tm.to_string());
            }
            if let Some(tp) = opt_str(params, "test_position") {
                ch.test_position = Some(tp.to_string());
            }
            if let Some(pt) = opt_f64(params, "test_pressure_mpa") {
                if pt < 0.0 {
                    return Err(invalid("test_pressure_mpa", "耐压试验压力不能为负"));
                }
                ch.test_pressure_mpa = Some(pt);
            }
            if let Some(v_override) = opt_f64(params, "chamber_volume_m3") {
                if v_override.is_finite() && v_override > 0.0 {
                    ch.extra.insert("volume_m3".into(), json!(v_override));
                }
            }

            let eff_v = ch
                .extra
                .get("volume_m3")
                .and_then(|v| v.as_f64())
                .filter(|&v| v > 0.0)
                .unwrap_or(vessel_vol_m3);

            let (ch_cat, note) = match ch.design_pressure_mpa {
                Some(p) if eff_v > 0.0 => {
                    let mg = if matches!(ch.toxicity_hazard.as_deref(), Some("extreme" | "high")) {
                        "first"
                    } else {
                        ch.medium_group.as_deref().unwrap_or("second")
                    };
                    let res = classify_tsg21(mg, p, eff_v);
                    ch.vessel_category = res.category.to_string();
                    (res.category.to_string(), res.note)
                }
                Some(_) => (
                    ch.vessel_category.clone(),
                    "尚未建模且未填写腔体容积，暂无法按图 A-1/A-2 划类".to_string(),
                ),
                None => (
                    ch.vessel_category.clone(),
                    "未填写设计压力，暂未划类".to_string(),
                ),
            };

            (target_id, ch_cat, eff_v, note)
        };

    // 3) 整机容器类别推导或人工覆写校验
    let mode = opt_str(params, "vessel_category_mode").unwrap_or("auto");
    if mode.eq_ignore_ascii_case("override") {
        let ov_cat = opt_str(params, "vessel_category_override").ok_or_else(|| {
            invalid(
                "vessel_category_override",
                "人工覆写模式下必须选择目标容器类别（I / II / III）",
            )
        })?;
        if !matches!(ov_cat, "I" | "II" | "III") {
            return Err(invalid(
                "vessel_category_override",
                "人工覆写容器类别仅支持 I / II / III",
            ));
        }
        let reason = opt_str(params, "vessel_category_override_reason").ok_or_else(|| {
            invalid(
                "vessel_category_override_reason",
                "人工覆写容器类别必须填写非空覆盖理由（TSG 21-2016 溯源要求）",
            )
        })?;
        doc.tech_spec.vessel_category = ov_cat.to_string();
        doc.tech_spec.vessel_category_source = "override".to_string();
        doc.tech_spec.vessel_category_override_reason = Some(reason.to_string());
    } else {
        let max_cat = overall_category(&doc.tech_spec.chambers);
        if max_cat.is_empty() {
            doc.tech_spec.vessel_category.clear();
            doc.tech_spec.vessel_category_source = "unset".to_string();
        } else {
            doc.tech_spec.vessel_category = max_cat;
            doc.tech_spec.vessel_category_source = "computed".to_string();
        }
        doc.tech_spec.vessel_category_override_reason = None;
    }

    let (revision, preview) = store::commit_or_preview(&mut doc)?;
    if !preview && !doc.tech_spec.design_code.trim().is_empty() {
        store::pref_set_str("default_design_code", &doc.tech_spec.design_code);
    }

    Ok(json!({
        "ok": true,
        "preview": preview,
        "vessel_tag": doc.tech_spec.vessel_tag,
        "vessel_name": doc.tech_spec.vessel_name,
        "design_code": doc.tech_spec.design_code,
        "vessel_category": doc.tech_spec.vessel_category,
        "vessel_category_label": category_label(&doc.tech_spec.vessel_category),
        "vessel_category_source": doc.tech_spec.vessel_category_source,
        "chamber_id": active_chamber_id,
        "chamber_category": chamber_category,
        "chamber_count": doc.tech_spec.chambers.len(),
        "effective_volume_m3": (eff_volume_m3 * 1000.0).round() / 1000.0,
        "classification_note": cls_note,
        "data_revision": revision,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tsg21_chart_a1_and_a2_golden_anchors() {
        // 第一组介质（图 A-1）：中泰高沸塔教训用例 + 典型化工设备
        assert_eq!(classify_tsg21("first", 0.7, 100.0).category, "II");
        assert_eq!(classify_tsg21("first", 1.77, 100.0).category, "III");
        assert_eq!(classify_tsg21("first", 2.16, 120.0).category, "III");
        assert_eq!(classify_tsg21("first", 0.8, 10.0).category, "II");

        // 图 A-1 折点与压线就高
        assert_eq!(classify_tsg21("first", 10.0, 4.0).category, "III");
        assert_eq!(classify_tsg21("first", 9.99, 4.0).category, "II");
        assert_eq!(classify_tsg21("first", 1.6, 31.25).category, "III");
        assert_eq!(classify_tsg21("first", 0.2, 5000.0).category, "III");

        // 第二组介质（图 A-2）
        assert_eq!(classify_tsg21("second", 0.8, 10.0).category, "I");
        assert_eq!(classify_tsg21("second", 1.59, 20.0).category, "I");
        assert_eq!(classify_tsg21("second", 1.6, 20.0).category, "II"); // 压 p=1.6 线就高
        assert_eq!(classify_tsg21("second", 1.6, 100.0).category, "II");
        assert_eq!(classify_tsg21("second", 1.6, 312.5).category, "III"); // 压折点就高
        assert_eq!(classify_tsg21("second", 1.5, 312.5).category, "I");
        assert_eq!(classify_tsg21("second", 10.0, 50.0).category, "III");
        assert_eq!(classify_tsg21("second", 9.99, 50.0).category, "II");
        assert_eq!(classify_tsg21("second", 0.51, 10_000.0).category, "III");
        assert_eq!(classify_tsg21("second", 0.49, 10_000.0).category, "I");
        assert_eq!(classify_tsg21("second", 0.11, 60_000.0).category, "III");
    }

    #[test]
    fn tsg21_non_regulated_below_scope() {
        let low_p = classify_tsg21("second", 0.08, 10.0);
        assert!(!low_p.regulated);
        assert_eq!(low_p.category, "non_regulated");

        let low_v = classify_tsg21("first", 2.0, 0.02);
        assert!(!low_v.regulated);
        assert_eq!(low_v.category, "non_regulated");

        let nan_p = classify_tsg21("first", f64::NAN, 10.0);
        assert!(!nan_p.regulated);
        assert_eq!(nan_p.category, "non_regulated");

        let nan_v = classify_tsg21("second", 1.6, f64::NAN);
        assert!(!nan_v.regulated);
        assert_eq!(nan_v.category, "non_regulated");
    }

    #[test]
    fn multi_chamber_takes_highest_category() {
        let mk = |id: &str, cat: &str| Chamber {
            id: id.into(),
            name: id.into(),
            vessel_category: cat.into(),
            design_pressure_mpa: None,
            work_pressure_mpa: None,
            design_temp_c: None,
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
        };
        assert_eq!(
            overall_category(&[mk("ch_1", "I"), mk("ch_2", "III")]),
            "III"
        );
        assert_eq!(overall_category(&[mk("ch_1", "I"), mk("ch_2", "II")]), "II");
        assert_eq!(overall_category(&[mk("ch_1", "non_regulated")]), "");
    }

    #[test]
    fn negative_pressure_returns_vacuum_note_not_invalid() {
        let vac = classify_tsg21("second", -0.05, 1.5);
        assert!(!vac.regulated);
        assert_eq!(vac.label, "真空/外压待核");
        assert!(vac.note.contains("负压"));
    }
}
