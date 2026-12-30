//! 主构件（筒节/封头/平盖/锥段）及钢衬自动衍生行 BOM 展开。

use super::*;

pub(super) fn push_main_rows(
    q: &AssemblyQuery<'_>,
    rows: &mut Vec<BomRow>,
    next_no_out: &mut usize,
) {
    let mut next_no = *next_no_out;
    // 记录已有显式 lining 附件的父构件 ID，防止与钢衬牌号自动推导重复计重
    let explicit_lining_parents: std::collections::HashSet<&str> = q
        .attachments()
        .iter()
        .filter(|att| att.kind == "lining")
        .filter_map(|att| att.parent_id.as_deref())
        .collect();

    for c in q.main_components() {
            let (di, tn) = main_di_tn(c);
            let mat = c
                .params
                .get("material")
                .and_then(|v| v.as_str())
                .unwrap_or("Q345R")
                .to_string();
            let mass = round2(estimate_main_mass_kg(c));
            let (name, spec, std_no, blank_note) = match c.kind.as_str() {
                "shell" => {
                    let len = c
                        .params
                        .get("length_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    let dev = PI * (di + tn);
                    (
                        "筒节",
                        format!("Ø{di:.0}×{tn:.0} L={len:.0}"),
                        "GB/T 150-2024",
                        format!(
                            "理论净下料 {:.0}×{len:.0}×{tn:.0} mm（中性层，不含压头/坡口/收缩余量）",
                            dev
                        ),
                    )
                }
                "elliptical_head" => (
                    "椭圆封头",
                    format!("EHA DN{di:.0}×{tn:.0}"),
                    "GB/T 25198-2023",
                    String::new(),
                ),
                "spherical_head" => (
                    "半球形封头",
                    format!("EHS DN{di:.0}×{tn:.0}"),
                    "GB/T 25198-2023",
                    String::new(),
                ),
                "dished_head" => (
                    "碟形封头",
                    format!("THA DN{di:.0}×{tn:.0}"),
                    "GB/T 25198-2023",
                    String::new(),
                ),
                "flat_head" => {
                    let fh_type = c
                        .params
                        .get("flat_head_type")
                        .and_then(|v| v.as_str())
                        .unwrap_or("welded");
                    let k = c
                        .params
                        .get("k_factor")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(match fh_type {
                            "flanged" => 0.33,
                            "bolted_blind" => 0.30,
                            _ => 0.40,
                        });
                    let type_cn = match fh_type {
                        "flanged" => "翻边平盖",
                        "bolted_blind" => "螺栓盲板平盖",
                        _ => "焊接平盖",
                    };
                    (
                        "平盖封头",
                        format!("FHA {type_cn} DN{di:.0}×{tn:.0} (K={k:.2})"),
                        "GB/T 150.3-2024",
                        String::new(),
                    )
                }
                "cone" => {
                    let is_knuckled = c
                        .params
                        .get("is_knuckled")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    let spec = if is_knuckled {
                        let rl = c
                            .params
                            .get("knuckle_radius_large_mm")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(0.0);
                        let rs = c
                            .params
                            .get("knuckle_radius_small_mm")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(0.0);
                        format!("CHB 折边锥段 DN{di:.0}×{tn:.0} rL={rl:.0}/rS={rs:.0}")
                    } else {
                        format!("CHA 无折边锥段 DN{di:.0}×{tn:.0}")
                    };
                    ("锥段/锥封头", spec, "GB/T 25198-2023", String::new())
                }
                _ => ("主构件", c.kind.clone(), "—", String::new()),
            };
            let lining_opt = catalog::lining_spec(&mat);
            rows.push(BomRow {
                item_no: next_no,
                id: c.id.clone(),
                category: "主构件".into(),
                name: name.into(),
                spec,
                standard: std_no.into(),
                material: mat.clone(),
                qty: 1,
                unit_mass_kg: mass,
                total_mass_kg: mass,
                blank_note,
            });
            next_no += 1;
            if let Some(lin) = lining_opt.filter(|_| !explicit_lining_parents.contains(c.id.as_str())) {
                let area_m2 = match c.kind.as_str() {
                    "shell" => {
                        let len = c
                            .params
                            .get("length_mm")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(0.0);
                        PI * di * len * 1e-6
                    }
                    "elliptical_head" => {
                        let h2 = c
                            .params
                            .get("straight_flange_mm")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(40.0);
                        (PI * (di * 0.5).powi(2) * 1.380_172_998 + PI * di * h2) * 1e-6
                    }
                    "spherical_head" => {
                        let h2 = c
                            .params
                            .get("straight_flange_mm")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(0.0);
                        (2.0 * PI * (di * 0.5).powi(2) + PI * di * h2) * 1e-6
                    }
                    "dished_head" => {
                        let h2 = c
                            .params
                            .get("straight_flange_mm")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(25.0);
                        (PI * (di * 0.5).powi(2) * 1.15 + PI * di * h2) * 1e-6
                    }
                    "cone" => {
                        let d_l = c
                            .params
                            .get("large_diameter_mm")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(di);
                        let d_s = c
                            .params
                            .get("small_diameter_mm")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(d_l * 0.5);
                        let h = c
                            .params
                            .get("length_mm")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(d_l * 0.5);
                        let dr = (d_l - d_s) * 0.5;
                        let slant = (dr * dr + h * h).sqrt();
                        PI * (d_l + d_s) * 0.5 * slant * 1e-6
                    }
                    _ => PI * (di * 0.5).powi(2) * 1e-6,
                };
                let lin_kg =
                    round2(area_m2 * (lin.default_thickness_mm * 1e-3) * lin.density_kg_m3);
                let mut note = format!(
                    "δ={}mm · 最高适用 {:.0}℃",
                    lin.default_thickness_mm, lin.max_temp_c
                );
                if !lin.vacuum_safe {
                    note.push_str(" · 严禁负压");
                }
                if !lin.vent_hole_allowed {
                    note.push_str(" · 禁开Φ6通气孔");
                }
                rows.push(BomRow {
                    item_no: next_no,
                    id: format!("{}_lining", c.id),
                    category: "防腐衬里".into(),
                    name: format!("{} 衬里", name),
                    spec: format!(
                        "{} δ={:.1}mm ({:.2}m²)",
                        lin.code, lin.default_thickness_mm, area_m2
                    ),
                    standard: lin.standard.into(),
                    material: lin.name_cn.into(),
                    qty: 1,
                    unit_mass_kg: lin_kg,
                    total_mass_kg: lin_kg,
                    blank_note: note,
                });
                next_no += 1;
                if c.kind == "shell" {
                    if let Some(vb) = catalog::find_vent_hole_boss(lin.code) {
                        if vb.vent_hole_allowed {
                            rows.push(BomRow {
                                item_no: next_no,
                                id: format!("{}_vent", c.id),
                                category: "衬里附件".into(),
                                name: "Φ6 通气检漏短管".into(),
                                spec: vb.boss_spec.into(),
                                standard: "HG/T 4088-2024".into(),
                                material: "Q235B / S30408".into(),
                                qty: 2,
                                unit_mass_kg: vb.unit_weight_kg,
                                total_mass_kg: round2(vb.unit_weight_kg * 2.0),
                                blank_note: "每节筒体对称开设 ≥2 处".into(),
                            });
                            next_no += 1;
                        }
                    }
                }
            }
        }
    *next_no_out = next_no;
}
