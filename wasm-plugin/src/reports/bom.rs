//! 设备零部件明细表（BOM）生成。

use super::format::{csv_escape, hex_nut_mass_kg, round2, round3, BomRow};
use crate::catalog;
use crate::mass;
use crate::panel;
use crate::query::{main_di_tn, AssemblyQuery};
use crate::schema::{Document, MainComponent};
use crate::tech_spec;
use serde_json::{json, Value};
use std::f64::consts::PI;

fn estimate_main_mass_kg(c: &MainComponent) -> f64 {
    mass::main_mass_kg(c)
}

/// `(id, name, spec, qty, blank_note, weight)`
type WeightedBomPart = (String, String, String, u32, String, f64);

/// 按几何体积权重将组合件总重分配到中文子部件，末项补差确保质量严格守恒。
#[allow(clippy::too_many_arguments)]
fn push_weighted_subparts(
    rows: &mut Vec<BomRow>,
    next_no: &mut usize,
    category: &str,
    standard: &str,
    material: &str,
    total_kg: f64,
    parts: Vec<WeightedBomPart>,
) {
    if parts.is_empty() {
        return;
    }
    let sum_w: f64 = parts.iter().map(|p| p.5.max(0.0)).sum();
    let last_idx = parts.len() - 1;
    let mut allocated = 0.0_f64;
    for (pi, (pid, pname, pspec, qty, note, weight)) in parts.into_iter().enumerate() {
        let part_kg = if pi == last_idx {
            round2((total_kg - allocated).max(0.0))
        } else {
            let kg = round2(total_kg * (weight.max(0.0) / sum_w.max(1.0)));
            allocated += kg;
            kg
        };
        let unit_kg = if qty > 0 {
            round2(part_kg / qty as f64)
        } else {
            0.0
        };
        rows.push(BomRow {
            item_no: *next_no,
            id: pid,
            category: category.into(),
            name: pname,
            spec: pspec,
            standard: standard.into(),
            material: material.into(),
            qty,
            unit_mass_kg: unit_kg,
            total_mass_kg: part_kg,
            blank_note: note,
        });
        *next_no += 1;
    }
}

/// 按标准螺栓孔径精确映射公制双头螺柱公称直径（避免 `hole - 2` 反推出 M31/M37/M43/M49 等非标规格）。
fn hole_to_metric_bolt_d(hole_mm: f64) -> f64 {
    const TABLE: &[(f64, f64)] = &[
        (14.0, 12.0),
        (16.0, 14.0),
        (18.0, 16.0),
        (22.0, 20.0),
        (24.0, 22.0),
        (26.0, 24.0),
        (30.0, 27.0),
        (33.0, 30.0),
        (36.0, 33.0),
        (39.0, 36.0),
        (42.0, 39.0),
        (45.0, 42.0),
        (48.0, 45.0),
        (51.0, 48.0),
        (56.0, 52.0),
        (60.0, 56.0),
        (68.0, 64.0),
    ];
    TABLE
        .iter()
        .min_by(|a, b| (a.0 - hole_mm).abs().total_cmp(&(b.0 - hole_mm).abs()))
        .map(|x| x.1)
        .unwrap_or(16.0)
}

/// 纯函数生成 BOM 明细表（含配对垫片/紧固件与筒节中性层理论净下料列）。
pub fn build_bom(doc: &Document, include_fasteners: bool) -> Value {
    let mut rows: Vec<BomRow> = Vec::new();
    let mut next_no = 1usize;
    let q = AssemblyQuery::from_doc(doc);

    // 记录已有显式 lining 附件的父构件 ID，防止与钢衬牌号自动推导重复计重
    let explicit_lining_parents: std::collections::HashSet<&str> = q
        .attachments()
        .iter()
        .filter(|att| att.kind == "lining")
        .filter_map(|att| att.parent_id.as_deref())
        .collect();

    if q.assembly().is_some() {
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

        for att in q.attachments() {
            let mat = att
                .params
                .get("material")
                .and_then(|v| v.as_str())
                .unwrap_or("Q345R")
                .to_string();
            let rho = catalog::density_kg_m3(&mat);
            match att.kind.as_str() {
                "nozzle_manhole"
                    if att.params.get("is_manhole").and_then(|v| v.as_bool()) == Some(true) =>
                {
                    let tag = att
                        .params
                        .get("tag")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&att.id);
                    let std_no = att
                        .params
                        .get("standard")
                        .and_then(|v| v.as_str())
                        .unwrap_or("HG/T 21518-2014");
                    let dn = att.params.get("dn").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let is_handhole = std_no.contains("21528")
                        || std_no.contains("21529")
                        || std_no.contains("21530")
                        || std_no.contains("21531")
                        || std_no.contains("21532")
                        || std_no.contains("21533")
                        || std_no.contains("21534")
                        || std_no.contains("21535")
                        || dn <= 260.0;
                    let part_cn = if is_handhole { "手孔" } else { "人孔" };
                    let neck_cn = if is_handhole { "短节" } else { "筒节" };
                    let rating = att
                        .params
                        .get("pressure_rating")
                        .and_then(|v| v.as_str())
                        .unwrap_or("PN16");
                    let od = att
                        .params
                        .get("pipe_od_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(dn);
                    let md = catalog::manhole_dims(std_no, dn, rating);
                    let wall = att
                        .params
                        .get("neck_s_mm")
                        .or_else(|| att.params.get("pipe_thickness_mm"))
                        .and_then(|v| v.as_f64())
                        .unwrap_or_else(|| {
                            catalog::manhole_std_neck(std_no, dn, rating)
                                .map(|(s, _, _)| s)
                                .unwrap_or(10.0)
                        });
                    let flg_od = att
                        .params
                        .get("flange_od_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(md.flange_od_mm);
                    let flg_t = att
                        .params
                        .get("flange_thickness_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(md.flange_thk_mm);
                    let cover_t = att
                        .params
                        .get("cover_thickness_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(md.cover_thk_mm);
                    let flange_type = att
                        .params
                        .get("flange_type")
                        .and_then(|v| v.as_str())
                        .unwrap_or_else(|| {
                            if std_no.contains("21515")
                                || std_no.contains("21516")
                                || std_no.contains("21519")
                                || std_no.contains("21522")
                                || std_no.contains("21525")
                                || std_no.contains("21526")
                                || std_no.contains("21527")
                                || std_no.contains("21528")
                                || std_no.contains("21529")
                                || std_no.contains("21533")
                                || std_no.contains("21534")
                                || std_no.contains("21535")
                                || std_no.contains("47021")
                            {
                                "PL"
                            } else if std_no.contains("21517")
                                || std_no.contains("21520")
                                || std_no.contains("21523")
                                || std_no.contains("21530")
                            {
                                "SO"
                            } else {
                                "WN"
                            }
                        });
                    let h1 = att
                        .params
                        .get("h1_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or_else(|| {
                            let proj = att
                                .params
                                .get("projection_mm")
                                .and_then(|v| v.as_f64())
                                .unwrap_or(0.0);
                            if proj > 0.0 {
                                proj
                            } else {
                                catalog::manhole_std_neck(std_no, dn, rating)
                                    .map(|(_, h1, _)| h1)
                                    .unwrap_or(250.0)
                            }
                        });
                    let bolt_count = att
                        .params
                        .get("bolt_count")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(md.bolt_count as f64)
                        .max(0.0) as u32;
                    let bolt_dia = att
                        .params
                        .get("bolt_dia_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(md.bolt_dia_mm);
                    let bolt_len = att
                        .params
                        .get("bolt_len_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(md.bolt_len_mm);
                    let r_o = od * 0.5;
                    let r_i = (r_o - wall).max(0.0);
                    // 扣除与法兰内孔~管外径重叠段高度 flg_t，避免管颈与法兰重复计重
                    let neck_net_len = if flg_od > 0.0 && flg_t > 0.0 {
                        (h1 - flg_t).max(0.0)
                    } else {
                        h1
                    };
                    let neck_kg = round2(PI * (r_o * r_o - r_i * r_i) * neck_net_len * 1e-9 * rho);
                    rows.push(BomRow {
                        item_no: next_no,
                        id: att.id.clone(),
                        category: part_cn.into(),
                        name: format!("{part_cn} {tag} {neck_cn}"),
                        spec: format!("Ø{od:.0}×{wall:.1} L={h1:.0}"),
                        standard: std_no.into(),
                        material: mat.clone(),
                        qty: 1,
                        unit_mass_kg: neck_kg,
                        total_mass_kg: neck_kg,
                        blank_note: format!("按 {std_no} 成套供货"),
                    });
                    next_no += 1;

                    let mh_facing = att
                        .params
                        .get("facing")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| {
                            crate::standards::manhole::default_manhole_facing(std_no, rating)
                        });

                    if flg_od > 0.0 && flg_t > 0.0 {
                        let flg_kg = round2(
                            PI * ((flg_od * 0.5).powi(2) - r_i * r_i).max(0.0) * flg_t * 1e-9 * rho,
                        );
                        rows.push(BomRow {
                            item_no: next_no,
                            id: format!("{}_flange", att.id),
                            category: part_cn.into(),
                            name: format!("{part_cn} {tag} 法兰"),
                            spec: format!(
                                "{flange_type} DN{dn:.0}-{rating} D{flg_od:.0} b{flg_t:.0} {mh_facing}"
                            ),
                            standard: std_no.into(),
                            material: mat.clone(),
                            qty: 1,
                            unit_mass_kg: flg_kg,
                            total_mass_kg: flg_kg,
                            blank_note: String::new(),
                        });
                        next_no += 1;
                    }

                    if cover_t > 0.0 && flg_od > 0.0 {
                        let cover_kg = round2(PI * (flg_od * 0.5).powi(2) * cover_t * 1e-9 * rho);
                        rows.push(BomRow {
                            item_no: next_no,
                            id: format!("{}_cover", att.id),
                            category: part_cn.into(),
                            name: format!("{part_cn} {tag} 盖"),
                            spec: format!("BL DN{dn:.0} Ø{flg_od:.0}×{cover_t:.0}"),
                            standard: std_no.into(),
                            material: mat.clone(),
                            qty: 1,
                            unit_mass_kg: cover_kg,
                            total_mass_kg: cover_kg,
                            blank_note: String::new(),
                        });
                        next_no += 1;
                    }

                    if include_fasteners {
                        let pn_gsk = catalog::pn_gasket_dims(rating, dn);
                        let gsk_id = pn_gsk.map(|g| g.d1_mm).unwrap_or(dn.max(10.0));
                        let gsk_od = pn_gsk
                            .map(|g| g.d4_mm)
                            .unwrap_or_else(|| (md.bolt_circle_mm - md.bolt_hole_mm - 4.0).max(gsk_id + 30.0));
                        let gsk_t = pn_gsk.map(|g| g.wind_thk_mm).unwrap_or(3.0);
                        let mh_gsk_kg = round2(
                            (PI * ((gsk_od * 0.5).powi(2) - (gsk_id * 0.5).powi(2)).max(0.0)
                                * gsk_t
                                * 1e-9
                                * 2200.0)
                                .max(0.05),
                        );
                        rows.push(BomRow {
                            item_no: next_no,
                            id: format!("{}_gasket", att.id),
                            category: "垫片".into(),
                            name: format!("{part_cn} {tag} 垫片"),
                            spec: format!("DN{dn:.0}-{rating} {mh_facing}"),
                            standard: format!("{std_no} 配套"),
                            material: "非石棉纤维橡胶 / 304+柔性石墨".into(),
                            qty: 1,
                            unit_mass_kg: mh_gsk_kg,
                            total_mass_kg: mh_gsk_kg,
                            blank_note: String::new(),
                        });
                        next_no += 1;

                        if bolt_count > 0 && bolt_dia > 0.0 {
                            let bd_m = bolt_dia * 1e-3;
                            let bl_m = bolt_len * 1e-3;
                            let stud_kg = PI * (bd_m * 0.5).powi(2) * bl_m * 7850.0;
                            let per_set_kg = round2(stud_kg + 2.0 * hex_nut_mass_kg(bolt_dia));
                            let bolts_kg = round2(per_set_kg * bolt_count as f64);
                            rows.push(BomRow {
                                item_no: next_no,
                                id: format!("{}_bolts", att.id),
                                category: "紧固件".into(),
                                name: format!("{part_cn} {tag} 紧固件"),
                                spec: format!(
                                    "{bolt_count}×M{bolt_dia:.0}×{bolt_len:.0}（双头螺柱/活节螺栓配螺母）"
                                ),
                                standard: format!("{std_no} 配套"),
                                material: "35CrMoA / 30CrMoA".into(),
                                qty: bolt_count,
                                unit_mass_kg: per_set_kg,
                                total_mass_kg: bolts_kg,
                                blank_note: String::new(),
                            });
                            next_no += 1;
                        } else {
                            let clamp_kg = if is_handhole { 3.5 } else { 8.5 };
                            rows.push(BomRow {
                                item_no: next_no,
                                id: format!("{}_clamp", att.id),
                                category: "紧固件".into(),
                                name: format!("{part_cn} {tag} 旋柄快开压紧机构"),
                                spec: format!("DN{dn:.0} 横梁+压紧丝杠+旋柄"),
                                standard: format!("{std_no} 配套"),
                                material: "Q235B / 45# 钢".into(),
                                qty: 1,
                                unit_mass_kg: clamp_kg,
                                total_mass_kg: clamp_kg,
                                blank_note: String::new(),
                            });
                            next_no += 1;
                        }
                    }
                }
                "nozzle_manhole" => {
                    let tag = att
                        .params
                        .get("tag")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&att.id);
                    let dn = att.params.get("dn").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let od = att
                        .params
                        .get("pipe_od_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(dn);
                    let wall = att
                        .params
                        .get("pipe_thickness_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(6.0);
                    let with_flange = att
                        .params
                        .get("with_flange")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(true);
                    let with_blind = att
                        .params
                        .get("with_blind")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    let flg_od = att
                        .params
                        .get("flange_od_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    let flg_t = att
                        .params
                        .get("flange_thickness_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    let proj = att
                        .params
                        .get("projection_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(200.0);
                    let inner = att
                        .params
                        .get("inner_protrusion_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    let proj_from = att
                        .params
                        .get("projection_from")
                        .and_then(|v| v.as_str())
                        .unwrap_or("flange_face");
                    let len = proj + inner;
                    let pipe_net_len = if with_flange
                        && flg_od > od
                        && flg_t > 0.0
                        && proj_from == "flange_face"
                    {
                        (proj - flg_t).max(0.0) + inner
                    } else {
                        len
                    };
                    let r_o = od * 0.5;
                    let r_i = (r_o - wall).max(0.0);
                    let pipe_kg = round2(PI * (r_o * r_o - r_i * r_i) * pipe_net_len * 1e-9 * rho);
                    let is_forged = att
                        .params
                        .get("forged_neck")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    let (noz_name, noz_std, noz_note) = if is_forged {
                        (
                            format!("整体补强锻件接管 {tag}"),
                            "ASME B16.5 LWN / HG/T 20615-2009 (锻件材料 NB/T 47008-2017)".to_string(),
                            "自增强锻件接管，免补强圈".to_string(),
                        )
                    } else {
                        (
                            format!("接管 {tag}"),
                            "GB/T 9948-2025 / GB/T 13296-2023".to_string(),
                            String::new(),
                        )
                    };
                    rows.push(BomRow {
                        item_no: next_no,
                        id: att.id.clone(),
                        category: "接管".into(),
                        name: noz_name,
                        spec: format!("Ø{od:.1}×{wall:.1} L={len:.0}"),
                        standard: noz_std,
                        material: mat.clone(),
                        qty: 1,
                        unit_mass_kg: pipe_kg,
                        total_mass_kg: pipe_kg,
                        blank_note: noz_note,
                    });
                    next_no += 1;

                    let flg_std = att
                        .params
                        .get("flange_standard")
                        .and_then(|v| v.as_str())
                        .unwrap_or("HG/T 20592-2009");
                    let rating = att
                        .params
                        .get("pressure_rating")
                        .and_then(|v| v.as_str())
                        .unwrap_or("PN16");
                    let flg_type = att
                        .params
                        .get("flange_type")
                        .and_then(|v| v.as_str())
                        .unwrap_or("WN");
                    let facing = att
                        .params
                        .get("facing")
                        .and_then(|v| v.as_str())
                        .unwrap_or("RF");

                    if with_flange && flg_od > od && flg_t > 0.0 {
                        let is_bl_type = flg_type.eq_ignore_ascii_case("BL");
                        let flg_area = if is_bl_type {
                            (flg_od * 0.5).powi(2)
                        } else {
                            ((flg_od * 0.5).powi(2) - r_i * r_i).max(0.0)
                        };
                        let flg_kg = round2(PI * flg_area * flg_t * 1e-9 * rho);
                        rows.push(BomRow {
                            item_no: next_no,
                            id: format!("{}_flange", att.id),
                            category: if is_bl_type { "盲板法兰" } else { "法兰" }.into(),
                            name: if is_bl_type {
                                format!("{tag} 盲板法兰")
                            } else {
                                format!("{tag} 法兰")
                            },
                            spec: format!("{flg_type} DN{dn:.0}-{rating} {facing}"),
                            standard: flg_std.into(),
                            material: mat.clone(),
                            qty: 1,
                            unit_mass_kg: flg_kg,
                            total_mass_kg: flg_kg,
                            blank_note: String::new(),
                        });
                        next_no += 1;

                        if with_blind && !is_bl_type {
                            let bl = catalog::flange_dims_by_type(flg_std, "BL", rating, dn, od);
                            let bl_od = if bl.od_mm > 0.0 { bl.od_mm } else { flg_od };
                            let bl_t = if bl.thickness_mm > 0.0 {
                                bl.thickness_mm
                            } else {
                                flg_t
                            };
                            let bl_kg = round2(PI * (bl_od * 0.5).powi(2) * bl_t * 1e-9 * rho);
                            rows.push(BomRow {
                                item_no: next_no,
                                id: format!("{}_blind", att.id),
                                category: "盲板法兰".into(),
                                name: format!("{tag} 配对盲板"),
                                spec: format!("BL DN{dn:.0}-{rating} {facing}"),
                                standard: flg_std.into(),
                                material: mat.clone(),
                                qty: 1,
                                unit_mass_kg: bl_kg,
                                total_mass_kg: bl_kg,
                                blank_note: String::new(),
                            });
                            next_no += 1;
                        }

                        if include_fasteners {
                            let fdims = catalog::flange_dims(flg_std, rating, dn, od);
                            let is_class = flg_std.contains("20615") || rating.starts_with("Class");
                            let (gasket_std, bolt_std, bolt_mat, bolt_spec) = if is_class {
                                (
                                    "HG/T 20631-2009",
                                    "HG/T 20634-2009",
                                    "ASTM A193 B7 / A194 2H",
                                    format!(
                                        "英寸制双头螺柱配螺母（配 Ø{:.0} 孔）",
                                        fdims.bolt_hole_mm
                                    ),
                                )
                            } else {
                                (
                                    "HG/T 20610-2009",
                                    "HG/T 20613-2009",
                                    "35CrMoA / 30CrMoA",
                                    format!(
                                        "公制双头螺柱配螺母（配 Ø{:.0} 孔）",
                                        fdims.bolt_hole_mm
                                    ),
                                )
                            };
                            let is_lined = catalog::lining_spec(&mat).is_some();
                            let pn_num = catalog::parse_rating_num(rating);
                            let pn_gsk = catalog::pn_gasket_dims(rating, dn);
                            let est_gsk_kg = {
                                let g_id = pn_gsk.map(|g| g.d1_mm).unwrap_or(od.max(10.0));
                                let g_od = pn_gsk
                                    .map(|g| g.d4_mm)
                                    .unwrap_or_else(|| (fdims.bolt_circle_mm - fdims.bolt_hole_mm - 4.0).max(g_id + 20.0));
                                let g_t = pn_gsk.map(|g| g.wind_thk_mm).unwrap_or(4.5);
                                round2(
                                    (PI * ((g_od * 0.5).powi(2) - (g_id * 0.5).powi(2)).max(0.0)
                                        * g_t
                                        * 1e-9
                                        * 2600.0)
                                        .max(0.04),
                                )
                            };
                            let (g_name, g_spec, g_std, g_mat, g_kg) = if is_lined {
                                (
                                    format!("{tag} PTFE 包覆垫"),
                                    format!("DN{dn:.0}-{rating} 衬里翻边专用"),
                                    "HG/T 4088-2024".to_string(),
                                    "PTFE包覆非金属".to_string(),
                                    est_gsk_kg,
                                )
                            } else if facing.eq_ignore_ascii_case("RJ") {
                                if let Some(rtj) = catalog::hgt20612_rtj_gasket(dn, pn_num) {
                                    (
                                        format!("{tag} 八角金属环垫"),
                                        format!(
                                            "{} DN{:.0} P={:.1}",
                                            rtj.ring_number, rtj.dn, rtj.pitch_dia_mm
                                        ),
                                        rtj.standard.to_string(),
                                        "304 / 软铁".to_string(),
                                        rtj.unit_weight_kg,
                                    )
                                } else {
                                    (
                                        format!("{tag} 金属环垫"),
                                        format!("DN{dn:.0}-{rating} RJ"),
                                        "HG/T 20612-2009".to_string(),
                                        "304 / 软铁".to_string(),
                                        round2((est_gsk_kg * 3.0).max(0.2)),
                                    )
                                }
                            } else if !is_class && pn_num >= 100 {
                                if let Some(kp) =
                                    catalog::hgt20611_kammprofile_gasket_for_pn(dn, pn_num)
                                {
                                    (
                                        format!("{tag} 金属齿形组合垫"),
                                        format!(
                                            "DN{:.0} Ø{:.0}×Ø{:.0}",
                                            kp.dn, kp.inner_d_mm, kp.outer_ring_od_mm
                                        ),
                                        kp.standard.to_string(),
                                        "304+柔性石墨".to_string(),
                                        kp.unit_weight_kg,
                                    )
                                } else {
                                    (
                                        format!("{tag} 金属齿形组合垫"),
                                        format!("DN{dn:.0}-{rating} {facing}"),
                                        "HG/T 20611-2009".to_string(),
                                        "304+柔性石墨".to_string(),
                                        round2((est_gsk_kg * 1.8).max(0.15)),
                                    )
                                }
                            } else {
                                (
                                    format!("{tag} 缠绕垫片"),
                                    format!("DN{dn:.0}-{rating} {facing}"),
                                    gasket_std.to_string(),
                                    "304+柔性石墨".to_string(),
                                    est_gsk_kg,
                                )
                            };
                            let bolt_note = if is_lined {
                                format!(
                                    "衬里翻边螺柱加长 +{:.0} mm",
                                    catalog::lining_flange_bolt_extra_mm(dn)
                                )
                            } else {
                                String::new()
                            };
                            rows.push(BomRow {
                                item_no: next_no,
                                id: format!("{}_gasket", att.id),
                                category: "垫片".into(),
                                name: g_name,
                                spec: g_spec,
                                standard: g_std,
                                material: g_mat,
                                qty: 1,
                                unit_mass_kg: g_kg,
                                total_mass_kg: g_kg,
                                blank_note: bolt_note,
                            });
                            next_no += 1;

                            let bolt_qty = fdims.bolt_count;
                            if bolt_qty > 0 {
                                let bolt_d = hole_to_metric_bolt_d(fdims.bolt_hole_mm);
                                let bolt_l = (2.0 * flg_t
                                    + if is_lined {
                                        catalog::lining_flange_bolt_extra_mm(dn)
                                    } else {
                                        0.0
                                    }
                                    + 2.0 * bolt_d
                                    + 12.0)
                                    .max(60.0);
                                let stud_kg =
                                    PI * (bolt_d * 0.5e-3).powi(2) * (bolt_l * 1e-3) * 7850.0;
                                let per_set_kg = round2(stud_kg + 2.0 * hex_nut_mass_kg(bolt_d));
                                let full_bolt_spec = if is_class {
                                    format!("{bolt_spec} ≈ M{bolt_d:.0}×{bolt_l:.0}")
                                } else {
                                    format!("M{bolt_d:.0}×{bolt_l:.0} 双头螺柱配螺母")
                                };
                                rows.push(BomRow {
                                    item_no: next_no,
                                    id: format!("{}_bolts", att.id),
                                    category: "紧固件".into(),
                                    name: format!("{tag} 紧固件"),
                                    spec: full_bolt_spec,
                                    standard: bolt_std.into(),
                                    material: bolt_mat.into(),
                                    qty: bolt_qty,
                                    unit_mass_kg: per_set_kg,
                                    total_mass_kg: round2(per_set_kg * bolt_qty as f64),
                                    blank_note: String::new(),
                                });
                                next_no += 1;
                            }
                        }
                    }
                }
                "repad" => {
                    let d_pad = att
                        .params
                        .get("repad_od_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    let t_pad = att
                        .params
                        .get("thickness_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    let kg = round2(mass::attachment_mass_kg(att));
                    rows.push(BomRow {
                        item_no: next_no,
                        id: att.id.clone(),
                        category: "补强圈".into(),
                        name: "补强圈".into(),
                        spec: format!("Ø{d_pad:.0}×{t_pad:.0}"),
                        standard: "NB/T 11025-2022".into(),
                        material: mat,
                        qty: 1,
                        unit_mass_kg: kg,
                        total_mass_kg: kg,
                        blank_note: String::new(),
                    });
                    next_no += 1;
                }
                "saddle" => {
                    let f = |k: &str, d: f64| {
                        att.params.get(k).and_then(|v| v.as_f64()).unwrap_or(d)
                    };
                    let stype = att
                        .params
                        .get("saddle_type")
                        .and_then(|v| v.as_str())
                        .unwrap_or("BI");
                    let end_cn = match att.params.get("end_kind").and_then(|v| v.as_str()) {
                        Some("sliding") => "滑动",
                        _ => "固定",
                    };
                    let shell_od = f("shell_od_mm", 2000.0);
                    let std_dims = catalog::saddle_standard_dims(shell_od, stype);
                    let h = f("center_height_mm", std_dims.center_height_mm);
                    let b1 = f("saddle_width_mm", std_dims.saddle_width_mm);
                    let l1 = f("base_width_mm", std_dims.base_width_mm);
                    let base_t = f("base_plate_thickness_mm", std_dims.base_thk_mm);
                    let web_t = f("web_thickness_mm", std_dims.web_thk_mm);
                    let wrap = f("wrap_angle_deg", if stype == "BII" { 150.0 } else { 120.0 });
                    let with_wear = att
                        .params
                        .get("with_wear_plate")
                        .or_else(|| att.params.get("wear_plate"))
                        .and_then(|v| v.as_bool())
                        .unwrap_or_else(|| {
                            crate::standards::saddle::default_saddle_with_wear(stype)
                        });
                    let wear_w = f("wear_width_mm", std_dims.wear_width_mm);
                    let wear_t = f("wear_plate_thickness_mm", std_dims.wear_thk_mm);
                    let wear_wrap = f("wear_plate_wrap_angle_deg", wrap + 12.0);
                    let rib_count = att
                        .params
                        .get("rib_count")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(std_dims.rib_count as u64) as u32;
                    let b2 = f("rib_width_mm", std_dims.rib_width_mm);
                    let b3 = f("rib_bottom_width_mm", std_dims.rib_bottom_width_mm).max(b2);
                    let rib_t = f("rib_thickness_mm", std_dims.rib_thk_mm);
                    let bolt_hole = f("bolt_hole_mm", std_dims.bolt_hole_mm);
                    let bolt_slot = f("bolt_slot_len_mm", std_dims.bolt_slot_len_mm);
                    let model_key = att
                        .params
                        .get("model_key")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let bolt_spec = att
                        .params
                        .get("bolt_spec")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let allow_kn = att
                        .params
                        .get("allowable_load_kn")
                        .and_then(|v| v.as_f64());

                    let mut notes: Vec<String> = Vec::new();
                    if !model_key.is_empty() {
                        notes.push(model_key.to_string());
                    }
                    if !bolt_spec.is_empty() {
                        notes.push(format!("地脚螺栓 {bolt_spec}"));
                    }
                    if let Some(q) = allow_kn {
                        notes.push(format!("允许载荷 {q:.0} kN"));
                    }
                    let hole_desc = if end_cn == "滑动" && bolt_slot > bolt_hole {
                        format!("长圆孔 Ø{bolt_hole:.0}×{bolt_slot:.0}")
                    } else {
                        format!("圆孔 Ø{bolt_hole:.0}")
                    };

                    // 按各子部件几何体积权重分配至整座总重 total_kg，最后一项补差保证子项之和精确等于总重
                    let total_kg = round2(mass::attachment_mass_kg(att));
                    let r_od = shell_od * 0.5;
                    let web_h = (h - r_od * (wrap * 0.5).to_radians().cos() - base_t).max(120.0);
                    let w_base = (l1 * b1 * base_t).max(1.0);
                    let w_web = (l1 * 0.85 * web_h * web_t).max(1.0);
                    let w_ribs = if rib_count > 0 {
                        (rib_count as f64 * ((b2 + b3) * 0.5) * web_h * 0.85 * rib_t).max(1.0)
                    } else {
                        0.0
                    };
                    let w_wear = if with_wear && wear_w > 0.0 && wear_t > 0.0 {
                        (r_od * wear_wrap.to_radians() * wear_w * wear_t).max(1.0)
                    } else {
                        0.0
                    };

                    let mut parts: Vec<(String, String, String, u32, String, f64)> = vec![
                        (
                            format!("{}_base", att.id),
                            format!("鞍式支座 {stype}({end_cn}) 底板"),
                            format!("{l1:.0}×{b1:.0}×δ{base_t:.0}（{hole_desc}）"),
                            1,
                            notes.join(" · "),
                            w_base,
                        ),
                        (
                            format!("{}_web", att.id),
                            format!("鞍式支座 {stype}({end_cn}) 腹板"),
                            format!("H={h:.0} 包角{wrap:.0}° δ{web_t:.0}"),
                            1,
                            String::new(),
                            w_web,
                        ),
                    ];
                    if rib_count > 0 {
                        parts.push((
                            format!("{}_ribs", att.id),
                            format!("鞍式支座 {stype}({end_cn}) 筋板"),
                            format!("宽{b2:.0}/{b3:.0}×δ{rib_t:.0}"),
                            rib_count,
                            String::new(),
                            w_ribs,
                        ));
                    }
                    if with_wear && wear_w > 0.0 && wear_t > 0.0 {
                        parts.push((
                            format!("{}_wear", att.id),
                            format!("鞍式支座 {stype}({end_cn}) 垫板"),
                            format!("宽{wear_w:.0}×δ{wear_t:.0} 包角{wear_wrap:.0}°"),
                            1,
                            String::new(),
                            w_wear,
                        ));
                    }

                    push_weighted_subparts(
                        &mut rows,
                        &mut next_no,
                        "支座",
                        "NB/T 47065.1-2018",
                        &mat,
                        total_kg,
                        parts,
                    );
                }
                "vessel_flange" => {
                    let std_no = att
                        .params
                        .get("standard")
                        .and_then(|v| v.as_str())
                        .unwrap_or("NB/T 47023-2012");
                    let dn = att
                        .params
                        .get("dn")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(1000.0);
                    let pn_mpa = att
                        .params
                        .get("pressure_mpa")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(1.6);
                    let od = att
                        .params
                        .get("od_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    let thk = att
                        .params
                        .get("thickness_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    let r_o = od * 0.5;
                    let r_i = dn * 0.5;
                    let kg = round2(PI * (r_o * r_o - r_i * r_i).max(0.0) * thk * 1e-9 * rho);
                    rows.push(BomRow {
                        item_no: next_no,
                        id: att.id.clone(),
                        category: "设备法兰".into(),
                        name: "容器设备法兰".into(),
                        spec: format!("DN{dn:.0} PN{pn_mpa:.1}MPa"),
                        standard: std_no.into(),
                        material: mat.clone(),
                        qty: 1,
                        unit_mass_kg: kg,
                        total_mass_kg: kg,
                        blank_note: String::new(),
                    });
                    next_no += 1;
                    if include_fasteners {
                        let gsk_opt = catalog::nbt47024_gasket_for_std(std_no, pn_mpa, dn);
                        if let Some(g) = gsk_opt {
                            rows.push(BomRow {
                                item_no: next_no,
                                id: format!("{}_gasket", att.id),
                                category: "垫片".into(),
                                name: "容器法兰垫片".into(),
                                spec: format!(
                                    "DN{:.0} Ø{:.0}×Ø{:.0}×{:.1}",
                                    g.dn, g.inner_d_mm, g.outer_d_mm, g.thickness_mm
                                ),
                                standard: g.standard.into(),
                                material: "304+石墨/非金属".into(),
                                qty: 1,
                                unit_mass_kg: g.unit_weight_kg,
                                total_mass_kg: g.unit_weight_kg,
                                blank_note: String::new(),
                            });
                            next_no += 1;
                        }
                        let stud_opt = catalog::vessel_flange_dims(std_no, pn_mpa, dn)
                            .and_then(|vf| {
                                catalog::nbt47027_stud_for_flange(
                                    pn_mpa,
                                    dn,
                                    vf.bolt_spec,
                                    vf.bolt_count,
                                    vf.thickness_mm,
                                    gsk_opt.map(|g| g.thickness_mm).unwrap_or(3.0),
                                )
                            })
                            .or_else(|| catalog::nbt47027_stud(pn_mpa, dn));
                        if let Some(st) = stud_opt {
                            let u_kg = round2(
                                PI * (st.bolt_dia_mm * 0.5e-3).powi(2)
                                    * (st.length_mm * 1e-3)
                                    * 7850.0
                                    + 2.0 * hex_nut_mass_kg(st.bolt_dia_mm),
                            );
                            rows.push(BomRow {
                                item_no: next_no,
                                id: format!("{}_studs", att.id),
                                category: "紧固件".into(),
                                name: "容器法兰双头螺柱".into(),
                                spec: format!("{}×{:.0}", st.bolt_spec, st.length_mm),
                                standard: st.standard.into(),
                                material: "35CrMoA".into(),
                                qty: st.count,
                                unit_mass_kg: u_kg,
                                total_mass_kg: round2(u_kg * st.count as f64),
                                blank_note: String::new(),
                            });
                            next_no += 1;
                        }
                    }
                }
                "tube_bundle" => {
                    let od = att
                        .params
                        .get("tube_od_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(25.0);
                    let wall = att
                        .params
                        .get("tube_wall_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(2.5);
                    let tlen = att
                        .params
                        .get("tube_length_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(4000.0);
                    let tcnt = att
                        .params
                        .get("actual_tube_count")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0) as u32;
                    let area = att
                        .params
                        .get("heat_transfer_area_m2")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    let t_kg = att
                        .params
                        .get("tubes_mass_kg")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    let ts_od = att
                        .params
                        .get("tubesheet_od_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    let ts_t = att
                        .params
                        .get("tubesheet_thickness_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(40.0);
                    let ts_kg = att
                        .params
                        .get("tubesheets_mass_kg")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    let bf_cnt = att
                        .params
                        .get("baffle_count")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0) as u32;
                    let bf_t = att
                        .params
                        .get("baffle_thickness_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(8.0);
                    let bf_cut = att
                        .params
                        .get("baffle_cut_pct")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(25.0);
                    let bf_kg = att
                        .params
                        .get("baffles_mass_kg")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    let rod_d = att
                        .params
                        .get("tie_rod_dia_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(12.0);
                    let rod_cnt = att
                        .params
                        .get("tie_rod_count")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(4) as u32;
                    let rod_kg = att
                        .params
                        .get("tie_rods_mass_kg")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    let pitch = att
                        .params
                        .get("tube_pitch_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(32.0);
                    let u_tube = if tcnt > 0 {
                        round2(t_kg / tcnt as f64)
                    } else {
                        0.0
                    };
                    rows.push(BomRow {
                        item_no: next_no,
                        id: format!("{}_tubes", att.id),
                        category: "换热器管束".into(),
                        name: "换热管".into(),
                        spec: format!("Φ{od:.0}×{wall:.1} L={tlen:.0}"),
                        standard: "GB/T 13296-2023 / GB/T 9948-2025".into(),
                        material: mat.clone(),
                        qty: tcnt.max(1),
                        unit_mass_kg: u_tube,
                        total_mass_kg: round2(t_kg),
                        blank_note: format!("中心距 {pitch:.0}mm · 换热面积 {area:.2}m²"),
                    });
                    next_no += 1;
                    rows.push(BomRow {
                        item_no: next_no,
                        id: format!("{}_tubesheets", att.id),
                        category: "换热器管束".into(),
                        name: "管板".into(),
                        spec: format!("Ø{ts_od:.0}×δ{ts_t:.0}"),
                        standard: "GB/T 151-2026".into(),
                        material: mat.clone(),
                        qty: 2,
                        unit_mass_kg: round2(ts_kg * 0.5),
                        total_mass_kg: round2(ts_kg),
                        blank_note: String::new(),
                    });
                    next_no += 1;
                    if bf_cnt > 0 {
                        rows.push(BomRow {
                            item_no: next_no,
                            id: format!("{}_baffles", att.id),
                            category: "换热器管束".into(),
                            name: "弓形折流板".into(),
                            spec: format!("δ{bf_t:.0} 切口率 {bf_cut:.0}%"),
                            standard: "GB/T 151-2026".into(),
                            material: mat.clone(),
                            qty: bf_cnt,
                            unit_mass_kg: round2(bf_kg / bf_cnt as f64),
                            total_mass_kg: round2(bf_kg),
                            blank_note: String::new(),
                        });
                        next_no += 1;
                    }
                    rows.push(BomRow {
                        item_no: next_no,
                        id: format!("{}_tierods", att.id),
                        category: "换热器管束".into(),
                        name: "拉杆及定距管".into(),
                        spec: format!("Φ{rod_d:.0} (GB/T 151-2026)"),
                        standard: "GB/T 151-2026".into(),
                        material: mat,
                        qty: rod_cnt,
                        unit_mass_kg: if rod_cnt > 0 {
                            round2(rod_kg / rod_cnt as f64)
                        } else {
                            0.0
                        },
                        total_mass_kg: round2(rod_kg),
                        blank_note: String::new(),
                    });
                    next_no += 1;
                }
                "tray_support_ring" => {
                    let di = att
                        .params
                        .get("diameter_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(1600.0);
                    let w = att
                        .params
                        .get("ring_width_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(65.0);
                    let t_r = att
                        .params
                        .get("thickness_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(10.0);
                    let kg = round2(mass::attachment_mass_kg(att));
                    rows.push(BomRow {
                        item_no: next_no,
                        id: att.id.clone(),
                        category: "塔内件".into(),
                        name: "塔板支承圈".into(),
                        spec: format!("Ø{di:.0} 宽{w:.0}×δ{t_r:.0}"),
                        standard: "JB/T 1205-2023".into(),
                        material: mat,
                        qty: 1,
                        unit_mass_kg: kg,
                        total_mass_kg: kg,
                        blank_note: String::new(),
                    });
                    next_no += 1;
                }
                "liquid_distributor" | "liquid_collector" => {
                    let d = att
                        .params
                        .get("diameter_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(1600.0);
                    let h = att
                        .params
                        .get("height_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(200.0);
                    let t_p = att
                        .params
                        .get("thickness_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(5.0);
                    let kg = round2(mass::attachment_mass_kg(att));
                    let cname = if att.kind == "liquid_distributor" {
                        "槽盘式液体分布器"
                    } else {
                        "液体收集器/受液盘"
                    };
                    rows.push(BomRow {
                        item_no: next_no,
                        id: att.id.clone(),
                        category: "塔内件".into(),
                        name: cname.into(),
                        spec: format!("Ø{d:.0}×H{h:.0} δ{t_p:.0}"),
                        standard: "HG/T 21513-2014".into(),
                        material: mat,
                        qty: 1,
                        unit_mass_kg: kg,
                        total_mass_kg: kg,
                        blank_note: String::new(),
                    });
                    next_no += 1;
                }
                "vertical_support" => {
                    let f = |k: &str, d: f64| {
                        att.params.get(k).and_then(|v| v.as_f64()).unwrap_or(d)
                    };
                    let stype = att
                        .params
                        .get("support_type")
                        .and_then(|v| v.as_str())
                        .unwrap_or("ear_lug");
                    let count = att
                        .params
                        .get("count")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(4)
                        .max(1) as u32;
                    let total_kg = round2(mass::attachment_mass_kg(att));
                    let parent_di = att
                        .parent_id
                        .as_deref()
                        .and_then(|pid| q.find_main(pid))
                        .map(|p| main_di_tn(p).0);
                    let di = f(
                        "di_mm",
                        parent_di.unwrap_or_else(|| f("shell_od_mm", 1600.0)),
                    );
                    let (std_no, parts): (&str, Vec<WeightedBomPart>) =
                        match stype {
                            "skirt" => {
                                let shell_od = f("shell_od_mm", di + 24.0);
                                let len = att
                                    .params
                                    .get("skirt_cylinder_length_mm")
                                    .and_then(Value::as_f64)
                                    .unwrap_or_else(|| f("skirt_length_mm", 2000.0));
                                let t_s = f("skirt_thickness_mm", 12.0);
                                let br_w = f("base_ring_width_mm", 150.0);
                                let br_t = f("base_ring_thickness_mm", 24.0);
                                let cap_t = f("cap_thickness_mm", 0.0);
                                let chair_h = f("chair_height_mm", 250.0);
                                let rib_t = t_s.max(12.0);
                                let pad_t = f("pad_thickness_mm", 0.0);
                                let pad_w = f("pad_width_mm", 0.0);
                                let pad_l = f("pad_length_mm", 0.0);
                                let n_bolts = att
                                    .params
                                    .get("anchor_bolt_count")
                                    .and_then(|v| v.as_u64())
                                    .unwrap_or(0) as u32;
                                let bolt_spec = att
                                    .params
                                    .get("anchor_bolt_spec")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("");
                                let with_hole = att
                                    .params
                                    .get("with_access_hole")
                                    .and_then(|v| v.as_bool())
                                    .unwrap_or(false);
                                let mut notes = Vec::new();
                                if n_bolts > 0 && !bolt_spec.is_empty() {
                                    notes.push(format!("地脚螺栓 {n_bolts}×{bolt_spec}"));
                                }
                                if with_hole {
                                    notes.push("带检修孔".to_string());
                                }
                                let w_shell = (PI * shell_od * len * t_s).max(1.0);
                                let w_base = (PI * (shell_od + br_w) * br_w * br_t).max(1.0);
                                let mut p = vec![
                                    (
                                        format!("{}_shell", att.id),
                                        "裙式支座 筒体".into(),
                                        format!("Ø{shell_od:.0}×δ{t_s:.0} H={len:.0}"),
                                        1,
                                        notes.join(" · "),
                                        w_shell,
                                    ),
                                    (
                                        format!("{}_base_ring", att.id),
                                        "裙式支座 基础环".into(),
                                        format!("宽{br_w:.0}×δ{br_t:.0}"),
                                        1,
                                        String::new(),
                                        w_base,
                                    ),
                                ];
                                if cap_t > 0.0 {
                                    let w_cap = (PI * (shell_od + br_w) * br_w * cap_t).max(1.0);
                                    p.push((
                                        format!("{}_cap_ring", att.id),
                                        "裙式支座 盖板环".into(),
                                        format!("宽{br_w:.0}×δ{cap_t:.0}"),
                                        1,
                                        String::new(),
                                        w_cap,
                                    ));
                                }
                                if n_bolts > 0 {
                                    let w_ribs = ((n_bolts * 2) as f64 * chair_h * br_w * rib_t).max(1.0);
                                    p.push((
                                        format!("{}_ribs", att.id),
                                        "裙式支座 螺栓座筋板".into(),
                                        format!("高{chair_h:.0}×δ{rib_t:.0}"),
                                        n_bolts * 2,
                                        String::new(),
                                        w_ribs,
                                    ));
                                }
                                if pad_t > 0.0 && n_bolts > 0 {
                                    let w_pads = (n_bolts as f64 * pad_w.max(40.0) * pad_l.max(40.0) * pad_t).max(1.0);
                                    p.push((
                                        format!("{}_pads", att.id),
                                        "裙式支座 垫板".into(),
                                        format!("{pad_w:.0}×{pad_l:.0}×δ{pad_t:.0}"),
                                        n_bolts,
                                        String::new(),
                                        w_pads,
                                    ));
                                }
                                ("NB/T 47041-2014", p)
                            }
                            "leg" => {
                                let leg_type = att
                                    .params
                                    .get("leg_type")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("BN");
                                let d = catalog::leg_support_dims_for(leg_type, di);
                                let od = f("leg_od_mm", d.pipe_od_mm);
                                let wall = f("leg_wall_mm", d.pipe_wall_mm);
                                let len = f("leg_length_mm", 1200.0);
                                let bw = f("base_width_mm", d.base_width_mm);
                                let bt = f("base_thk_mm", d.base_thk_mm);
                                let cover_t = f("cover_thk_mm", d.cover_thk_mm);
                                let with_pad = att
                                    .params
                                    .get("with_pad")
                                    .and_then(|v| v.as_bool())
                                    .unwrap_or(true);
                                let lt_u = leg_type.trim().to_ascii_uppercase();
                                let col_spec = if lt_u.starts_with('A') {
                                    format!("角钢 ∠{od:.0}×{wall:.0} L={len:.0}")
                                } else if lt_u.starts_with('C') {
                                    format!("H型钢 {od:.0}×{wall:.0} L={len:.0}")
                                } else {
                                    format!("Ø{od:.1}×{wall:.1} L={len:.0}")
                                };
                                let col_area = if lt_u.starts_with('A') {
                                    (2.0 * od - wall) * wall
                                } else if lt_u.starts_with('C') {
                                    let tw = f("section_web_thk_mm", d.web_thk_mm).max(wall);
                                    let tf = f("section_flange_thk_mm", d.flange_thk_mm).max(wall);
                                    2.0 * od * tf + (od - 2.0 * tf).max(10.0) * tw
                                } else {
                                    PI * ((od * 0.5).powi(2) - ((od * 0.5 - wall).max(0.0)).powi(2))
                                };
                                let mut p = vec![
                                    (
                                        format!("{}_column", att.id),
                                        format!("腿式支座 {leg_type} 支腿柱"),
                                        col_spec,
                                        count,
                                        String::new(),
                                        (col_area * len * count as f64).max(1.0),
                                    ),
                                    (
                                        format!("{}_base", att.id),
                                        format!("腿式支座 {leg_type} 底板"),
                                        format!("{bw:.0}×{bw:.0}×δ{bt:.0}"),
                                        count,
                                        String::new(),
                                        (bw * bw * bt * count as f64).max(1.0),
                                    ),
                                ];
                                if cover_t > 0.0 {
                                    p.push((
                                        format!("{}_cap", att.id),
                                        format!("腿式支座 {leg_type} 盖板"),
                                        format!(
                                            "{:.0}×{:.0}×δ{cover_t:.0}",
                                            d.cap_width_mm, d.cap_depth_mm
                                        ),
                                        count,
                                        String::new(),
                                        (d.cap_width_mm * d.cap_depth_mm * cover_t * count as f64)
                                            .max(1.0),
                                    ));
                                }
                                if with_pad {
                                    let pad_t = wall.max(6.0);
                                    p.push((
                                        format!("{}_pad", att.id),
                                        format!("腿式支座 {leg_type} 垫板"),
                                        format!("{:.0}×{:.0}", d.wear_w_mm, d.wear_h_mm),
                                        count,
                                        String::new(),
                                        (d.wear_w_mm * d.wear_h_mm * pad_t * count as f64).max(1.0),
                                    ));
                                }
                                ("NB/T 47065.2-2018", p)
                            }
                            "bracket" => {
                                let model = att
                                    .params
                                    .get("bracket_model")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("A");
                                let d = catalog::bracket_support_dims(model, di);
                                let mut p = vec![(
                                    format!("{}_base", att.id),
                                    format!("支承式支座 {model} 底板"),
                                    format!(
                                        "{:.0}×{:.0}×δ{:.0} 孔Ø{:.0}",
                                        d.base_l_mm, d.base_b_mm, d.base_thk_mm, d.bolt_hole_mm
                                    ),
                                    count,
                                    String::new(),
                                    (d.base_l_mm * d.base_b_mm * d.base_thk_mm * count as f64)
                                        .max(1.0),
                                )];
                                if d.is_pipe {
                                    let col_area = PI
                                        * ((d.col_od_mm * 0.5).powi(2)
                                            - ((d.col_od_mm * 0.5 - d.web_thk_mm).max(0.0)).powi(2));
                                    p.push((
                                        format!("{}_column", att.id),
                                        format!("支承式支座 {model} 钢管柱"),
                                        format!(
                                            "Ø{:.0}×δ{:.1} H={:.0}",
                                            d.col_od_mm, d.web_thk_mm, d.height_mm
                                        ),
                                        count,
                                        String::new(),
                                        (col_area * d.height_mm * count as f64).max(1.0),
                                    ));
                                } else {
                                    p.push((
                                        format!("{}_ribs", att.id),
                                        format!("支承式支座 {model} 筋板"),
                                        format!("高{:.0}×δ{:.0}", d.height_mm, d.web_thk_mm),
                                        count * 2,
                                        String::new(),
                                        (d.height_mm
                                            * d.base_l_mm
                                            * 0.8
                                            * d.web_thk_mm
                                            * (count * 2) as f64)
                                            .max(1.0),
                                    ));
                                }
                                if d.pad_thk_mm > 0.0 {
                                    p.push((
                                        format!("{}_pad", att.id),
                                        format!("支承式支座 {model} 垫板"),
                                        format!(
                                            "{:.0}×{:.0}×δ{:.0}",
                                            d.pad_w_mm, d.pad_h_mm, d.pad_thk_mm
                                        ),
                                        count,
                                        String::new(),
                                        (d.pad_w_mm * d.pad_h_mm * d.pad_thk_mm * count as f64)
                                            .max(1.0),
                                    ));
                                }
                                ("NB/T 47065.4-2018", p)
                            }
                            "rigid_ring" => {
                                let ser = att
                                    .params
                                    .get("ring_series")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("A");
                                let rr = catalog::ring_support_dims(ser, di);
                                let w_rings =
                                    (2.0 * PI * (rr.di_mm + rr.ring_width_mm) * rr.ring_width_mm * rr.ring_thk_mm)
                                        .max(1.0);
                                let w_ears = (rr.ear_count as f64
                                    * rr.ring_width_mm
                                    * rr.height_h_mm
                                    * rr.ring_thk_mm
                                    * 0.65)
                                    .max(1.0);
                                (
                                    "NB/T 47065.5-2018",
                                    vec![
                                        (
                                            format!("{}_rings", att.id),
                                            format!("刚性环支座 {}型 上下环板", rr.series),
                                            format!(
                                                "DN{:.0} 宽{:.0}×δ{:.0}",
                                                rr.di_mm, rr.ring_width_mm, rr.ring_thk_mm
                                            ),
                                            2,
                                            String::new(),
                                            w_rings,
                                        ),
                                        (
                                            format!("{}_ears", att.id),
                                            format!("刚性环支座 {}型 支耳组件", rr.series),
                                            format!("H={:.0} 配M{}", rr.height_h_mm, rr.bolt_dia_mm),
                                            rr.ear_count,
                                            String::new(),
                                            w_ears,
                                        ),
                                    ],
                                )
                            }
                            _ => {
                                let model = att
                                    .params
                                    .get("ear_model")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("B6");
                                let dims = catalog::ear_lug_dims(model);
                                let mut p = vec![
                                    (
                                        format!("{}_base", att.id),
                                        format!("耳式支座 {model} 底板"),
                                        format!(
                                            "{:.0}×{:.0}×δ{:.0} 孔Ø{:.0}",
                                            dims.base_width_mm,
                                            dims.base_depth_mm,
                                            dims.base_thk_mm,
                                            dims.bolt_hole_mm
                                        ),
                                        count,
                                        String::new(),
                                        (dims.base_width_mm
                                            * dims.base_depth_mm
                                            * dims.base_thk_mm
                                            * count as f64)
                                            .max(1.0),
                                    ),
                                    (
                                        format!("{}_ribs", att.id),
                                        format!("耳式支座 {model} 筋板"),
                                        format!("高{:.0}×δ{:.0}", dims.height_mm, dims.web_thk_mm),
                                        count * 2,
                                        String::new(),
                                        (dims.height_mm
                                            * dims.web_depth_mm
                                            * 0.65
                                            * dims.web_thk_mm
                                            * (count * 2) as f64)
                                            .max(1.0),
                                    ),
                                ];
                                if dims.cover_thk_mm > 0.0 {
                                    p.push((
                                        format!("{}_cover", att.id),
                                        format!("耳式支座 {model} 盖板"),
                                        format!(
                                            "{:.0}×δ{:.0}",
                                            dims.cover_width_mm, dims.cover_thk_mm
                                        ),
                                        count,
                                        String::new(),
                                        (dims.cover_width_mm
                                            * dims.cover_e_mm
                                            * dims.cover_thk_mm
                                            * count as f64)
                                            .max(1.0),
                                    ));
                                }
                                if dims.pad_thk_mm > 0.0 {
                                    p.push((
                                        format!("{}_pad", att.id),
                                        format!("耳式支座 {model} 垫板"),
                                        format!(
                                            "{:.0}×{:.0}×δ{:.0}",
                                            dims.pad_width_mm, dims.pad_height_mm, dims.pad_thk_mm
                                        ),
                                        count,
                                        String::new(),
                                        (dims.pad_width_mm
                                            * dims.pad_height_mm
                                            * dims.pad_thk_mm
                                            * count as f64)
                                            .max(1.0),
                                    ));
                                }
                                ("NB/T 47065.3-2018", p)
                            }
                        };
                    push_weighted_subparts(
                        &mut rows,
                        &mut next_no,
                        "支座",
                        std_no,
                        &mat,
                        total_kg,
                        parts,
                    );
                }
                "agitator" => {
                    let s_str = |k: &str, fb: &str| {
                        att.params
                            .get(k)
                            .and_then(|v| v.as_str())
                            .unwrap_or(fb)
                            .to_string()
                    };
                    let f_val = |k: &str| {
                        att.params
                            .get(k)
                            .and_then(|v| v.as_f64())
                            .unwrap_or(0.0)
                    };
                    let mot_model = s_str("motor_model", "YE3-132S-4");
                    let mot_std = s_str("motor_standard", "GB/T 28575-2020");
                    let mot_kw = f_val("motor_power_kw");
                    let mot_kg = round2(f_val("motor_mass_kg"));
                    rows.push(BomRow {
                        item_no: next_no,
                        id: format!("{}_motor", att.id),
                        category: "外购传动件".into(),
                        name: "立式防爆/高效电动机".into(),
                        spec: format!("{mot_model} {mot_kw:.2}kW B5立式"),
                        standard: mot_std,
                        material: "外购整机".into(),
                        qty: 1,
                        unit_mass_kg: mot_kg,
                        total_mass_kg: mot_kg,
                        blank_note: "外购标准件（按台采购）".into(),
                    });
                    next_no += 1;

                    let red_model = s_str("reducer_model", "BLD3-23");
                    let red_std = s_str("reducer_standard", "HG/T 3140-1978（BLD，尺寸/质量为估算）");
                    let rpm = f_val("speed_rpm");
                    let red_kg = round2(f_val("reducer_mass_kg"));
                    rows.push(BomRow {
                        item_no: next_no,
                        id: format!("{}_reducer", att.id),
                        category: "外购传动件".into(),
                        name: "立式减速机".into(),
                        spec: format!("{red_model} 输出{rpm:.0}转/分"),
                        standard: red_std,
                        material: "外购整机".into(),
                        qty: 1,
                        unit_mass_kg: red_kg,
                        total_mass_kg: red_kg,
                        blank_note: "外购标准件（按台采购）".into(),
                    });
                    next_no += 1;

                    let frm_model = s_str("frame_model", "DJ-50");
                    let frm_std = s_str("frame_standard", "HG/T 21566-1995");
                    let frm_kg = round2(f_val("frame_mass_kg"));
                    rows.push(BomRow {
                        item_no: next_no,
                        id: format!("{}_frame", att.id),
                        category: "外购传动件".into(),
                        name: "搅拌机架".into(),
                        spec: frm_model,
                        standard: frm_std,
                        material: "HT200/Q235B".into(),
                        qty: 1,
                        unit_mass_kg: frm_kg,
                        total_mass_kg: frm_kg,
                        blank_note: "外购标准件（含轴承）".into(),
                    });
                    next_no += 1;

                    let seal_lbl = s_str("seal_label", "釜用机械密封");
                    let seal_std = s_str("seal_standard", "HG/T 2098-2011");
                    let shaft_d = f_val("shaft_diam_mm");
                    let seal_kg = round2(f_val("seal_mass_kg") + f_val("base_flange_mass_kg"));
                    rows.push(BomRow {
                        item_no: next_no,
                        id: format!("{}_seal", att.id),
                        category: "外购传动件".into(),
                        name: format!("{seal_lbl}+安装底盖"),
                        spec: format!("轴径d{shaft_d:.0} / 底盖Ø{:.0}", f_val("base_flange_od_mm")),
                        standard: format!("{seal_std} / HG/T 21565-1995"),
                        material: "外购成套".into(),
                        qty: 1,
                        unit_mass_kg: seal_kg,
                        total_mass_kg: seal_kg,
                        blank_note: "外购标准件（含底盖与静环座）".into(),
                    });
                    next_no += 1;

                    let cpl_model = s_str("coupling_model", "D-d50");
                    let cpl_kg = round2(f_val("coupling_mass_kg"));
                    rows.push(BomRow {
                        item_no: next_no,
                        id: format!("{}_coupling", att.id),
                        category: "外购传动件".into(),
                        name: "联轴器".into(),
                        spec: cpl_model,
                        standard: "HG/T 21570-1995（D 型夹壳，尺寸/质量为估算）".into(),
                        material: "45钢".into(),
                        qty: 1,
                        unit_mass_kg: cpl_kg,
                        total_mass_kg: cpl_kg,
                        blank_note: "外购标准件".into(),
                    });
                    next_no += 1;

                    let imp_lbl = s_str("impeller_label", "桨式搅拌器");
                    let imp_d = f_val("impeller_diam_mm");
                    let stages = att
                        .params
                        .get("impeller_stages")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(2);
                    let shaft_l = f_val("shaft_length_mm");
                    let wet_kg = round2(f_val("shaft_impeller_mass_kg"));
                    rows.push(BomRow {
                        item_no: next_no,
                        id: format!("{}_wetted", att.id),
                        category: "搅拌接液件".into(),
                        name: format!("搅拌轴与{imp_lbl}"),
                        spec: format!("轴Ø{shaft_d:.0}×L{shaft_l:.0} + {stages}层桨Ø{imp_d:.0}"),
                        standard: "HG/T 3796.1~12-2005 / HG/T 20569-2013".into(),
                        material: mat,
                        qty: 1,
                        unit_mass_kg: wet_kg,
                        total_mass_kg: wet_kg,
                        blank_note: "厂内机加/焊接动平衡校验".into(),
                    });
                    next_no += 1;
                }
                "heating_coil" => {
                    let d_c = att
                        .params
                        .get("coil_diameter_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    let od = att
                        .params
                        .get("tube_od_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(57.0);
                    let turns = att
                        .params
                        .get("turns")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    let wall_t = att
                        .params
                        .get("pipe_thickness_mm")
                        .or_else(|| att.params.get("wall_thickness_mm"))
                        .and_then(|v| v.as_f64())
                        .unwrap_or(3.5);
                    let kg = round2(mass::attachment_mass_kg(att));
                    rows.push(BomRow {
                        item_no: next_no,
                        id: att.id.clone(),
                        category: "传热件".into(),
                        name: "加热盘管".into(),
                        spec: format!("Ø{od:.0}×{wall_t:.1} 盘径Ø{d_c:.0}×{turns:.0}圈"),
                        standard: "HG/T 20582-2020 / GB/T 13296-2023 / GB/T 9948-2025".into(),
                        material: mat,
                        qty: 1,
                        unit_mass_kg: kg,
                        total_mass_kg: kg,
                        blank_note: String::new(),
                    });
                    next_no += 1;
                }
                "stiffener_ring" => {
                    let wh = att
                        .params
                        .get("web_height_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(100.0);
                    let wt = att
                        .params
                        .get("web_thickness_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(10.0);
                    let kg = round2(mass::attachment_mass_kg(att));
                    rows.push(BomRow {
                        item_no: next_no,
                        id: att.id.clone(),
                        category: "加强件".into(),
                        name: "外压加强圈".into(),
                        spec: format!("{wh:.0}×{wt:.0}"),
                        standard: "GB/T 150.3-2024".into(),
                        material: mat,
                        qty: 1,
                        unit_mass_kg: kg,
                        total_mass_kg: kg,
                        blank_note: String::new(),
                    });
                    next_no += 1;
                }
                "lifting_lug" => {
                    let style = att
                        .params
                        .get("lug_style")
                        .and_then(|v| v.as_str())
                        .unwrap_or("SP");
                    let load_t = att
                        .params
                        .get("load_ton")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(5.0);
                    let role = att
                        .params
                        .get("lug_role")
                        .and_then(|v| v.as_str())
                        .unwrap_or_else(|| {
                            if att
                                .params
                                .get("is_tailing")
                                .and_then(|v| v.as_bool())
                                .unwrap_or(false)
                            {
                                "溜尾吊耳"
                            } else {
                                "主吊耳"
                            }
                        });
                    let total_kg = round2(mass::attachment_mass_kg(att));
                    let parts: Vec<WeightedBomPart> =
                        if style.eq_ignore_ascii_case("AX") {
                            let code = att
                                .params
                                .get("ax_spec_code")
                                .and_then(|v| v.as_str())
                                .unwrap_or("AX");
                            let pipe_od = att
                                .params
                                .get("pipe_od_mm")
                                .and_then(|v| v.as_f64())
                                .unwrap_or(140.0);
                            let pipe_l = att
                                .params
                                .get("length_l_mm")
                                .and_then(|v| v.as_f64())
                                .unwrap_or(200.0);
                            let w_pipe = (PI * pipe_od * pipe_l * 12.0).max(1.0);
                            let w_end = (PI * (pipe_od * 0.5 + 15.0).powi(2) * 14.0).max(1.0);
                            let w_pad = (PI * (pipe_od * 0.9).powi(2) * 12.0).max(1.0);
                            vec![
                                (
                                    format!("{}_pipe", att.id),
                                    format!("{role} 轴式吊耳 轴管"),
                                    format!("{code} Ø{pipe_od:.0}×L{pipe_l:.0}"),
                                    1,
                                    String::new(),
                                    w_pipe,
                                ),
                                (
                                    format!("{}_end", att.id),
                                    format!("{role} 轴式吊耳 挡板"),
                                    format!("Ø{:.0}×δ14", pipe_od + 30.0),
                                    1,
                                    String::new(),
                                    w_end,
                                ),
                                (
                                    format!("{}_pad", att.id),
                                    format!("{role} 轴式吊耳 补强垫板"),
                                    format!("Ø{:.0}×δ12", pipe_od * 1.8),
                                    1,
                                    String::new(),
                                    w_pad,
                                ),
                            ]
                        } else {
                            let d = catalog::lifting_lug_dims_for(style, load_t);
                            let w_plate =
                                (d.width_mm * d.height_mm.max(d.hole_center_mm * 1.4) * d.thickness_mm)
                                    .max(1.0);
                            let mut p = vec![(
                                format!("{}_plate", att.id),
                                format!("{role} {style}-{load_t:.1}t 耳板"),
                                format!("δ{:.0} 孔Ø{:.0}", d.thickness_mm, d.hole_dia_mm),
                                1,
                                String::new(),
                                w_plate,
                            )];
                            if d.ring_thk_mm > 0.0 {
                                let w_ring = (2.0
                                    * PI
                                    * ((d.ring_od_mm * 0.5).powi(2)
                                        - (d.hole_dia_mm * 0.5).powi(2))
                                    .max(1.0)
                                    * d.ring_thk_mm)
                                    .max(1.0);
                                p.push((
                                    format!("{}_ring", att.id),
                                    format!("{role} {style}-{load_t:.1}t 系绳环板"),
                                    format!("Ø{:.0}×δ{:.0}", d.ring_od_mm, d.ring_thk_mm),
                                    2,
                                    String::new(),
                                    w_ring,
                                ));
                            }
                            if d.pad_thk_mm > 0.0 {
                                let w_pad =
                                    (d.pad_width_mm * d.pad_height_mm * d.pad_thk_mm).max(1.0);
                                p.push((
                                    format!("{}_pad", att.id),
                                    format!("{role} {style}-{load_t:.1}t 补强垫板"),
                                    format!(
                                        "{:.0}×{:.0}×δ{:.0}",
                                        d.pad_width_mm, d.pad_height_mm, d.pad_thk_mm
                                    ),
                                    1,
                                    String::new(),
                                    w_pad,
                                ));
                            }
                            p
                        };
                    push_weighted_subparts(
                        &mut rows,
                        &mut next_no,
                        "附件",
                        "HG/T 21574-2018",
                        &mat,
                        total_kg,
                        parts,
                    );
                }
                "lining" => {
                    let code = att
                        .params
                        .get("lining_code")
                        .or_else(|| att.params.get("lining_material"))
                        .and_then(|v| v.as_str())
                        .unwrap_or(&mat);
                    let mat_cn = att
                        .params
                        .get("lining_name")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&mat)
                        .to_string();
                    let thk = att
                        .params
                        .get("thickness_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(4.0);
                    let len = att
                        .params
                        .get("lining_length_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    let area = att
                        .params
                        .get("lining_area_m2")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    let std_str = att
                        .params
                        .get("standard")
                        .and_then(|v| v.as_str())
                        .unwrap_or("HG/T 4088-2024");
                    let kg = round2(
                        att.params
                            .get("mass_kg")
                            .and_then(|v| v.as_f64())
                            .unwrap_or_else(|| mass::attachment_mass_kg(att)),
                    );
                    let layers = att
                        .params
                        .get("lining_layers")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(1);
                    let base_t = att
                        .params
                        .get("base_layer_thickness_mm")
                        .and_then(|v| v.as_f64());
                    let top_t = att
                        .params
                        .get("top_layer_thickness_mm")
                        .and_then(|v| v.as_f64());
                    let corner_r = att
                        .params
                        .get("corner_fillet_r_mm")
                        .and_then(|v| v.as_f64());
                    let heads_cnt = att
                        .params
                        .get("covered_heads")
                        .and_then(|v| v.as_array())
                        .map(|a| a.len())
                        .unwrap_or(0);
                    let nozzles_cnt = att
                        .params
                        .get("covered_nozzles")
                        .and_then(|v| v.as_array())
                        .map(|a| a.len())
                        .unwrap_or(0);
                    let mut note_parts: Vec<String> = Vec::new();
                    if layers >= 2 {
                        if let (Some(bt), Some(tt)) = (base_t, top_t) {
                            note_parts.push(format!("双层({bt:.1}+{tt:.1}mm)"));
                        } else {
                            note_parts.push("双层结构".into());
                        }
                    }
                    if let Some(cr) = corner_r {
                        note_parts.push(format!("内转角R{cr:.0}"));
                    }
                    if heads_cnt > 0 || nozzles_cnt > 0 {
                        note_parts.push(format!("含封头{heads_cnt}件·管口翻边{nozzles_cnt}处"));
                    }
                    if att
                        .params
                        .get("with_vent_hole")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false)
                    {
                        let boss = att
                            .params
                            .get("vent_hole_boss")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Φ6 通气检漏孔");
                        note_parts.push(format!("配 {boss}"));
                    } else if let Some(ls) = catalog::lining_spec(code) {
                        if !ls.vent_hole_allowed {
                            note_parts.push("禁开Φ6通气孔".into());
                        }
                    }
                    let spec_str = if layers >= 2 {
                        format!("双层 δ{thk:.1}×L{len:.0} ({area:.2}m²)")
                    } else {
                        format!("δ{thk:.1}×L{len:.0} ({area:.2}m²)")
                    };
                    rows.push(BomRow {
                        item_no: next_no,
                        id: att.id.clone(),
                        category: "防腐衬里".into(),
                        name: format!("防腐内衬层 {code}"),
                        spec: spec_str,
                        standard: std_str.into(),
                        material: mat_cn,
                        qty: 1,
                        unit_mass_kg: kg,
                        total_mass_kg: kg,
                        blank_note: note_parts.join(" · "),
                    });
                    next_no += 1;
                }
                "platform" => {
                    let width = att
                        .params
                        .get("platform_width_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(800.0);
                    let arc_deg = att
                        .params
                        .get("platform_arc_deg")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(180.0);
                    let area = att
                        .params
                        .get("platform_area_m2")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    let rail_h = att
                        .params
                        .get("rail_height_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(1050.0);
                    let toe_h = att
                        .params
                        .get("toeboard_height_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(100.0);
                    let brk_cnt = att
                        .params
                        .get("bracket_count")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(4)
                        .max(1) as u32;
                    let std_str = att
                        .params
                        .get("standard")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or("GB 4053.3-2025");
                    let total_kg = round2(
                        att.params
                            .get("mass_kg")
                            .and_then(|v| v.as_f64())
                            .unwrap_or_else(|| mass::attachment_mass_kg(att)),
                    );
                    let deck_spec = if area > 0.0 {
                        format!("W={width:.0} {arc_deg:.0}° ({area:.2}m²)")
                    } else {
                        format!("W={width:.0} {arc_deg:.0}°")
                    };
                    let parts = vec![
                        (
                            format!("{}_deck", att.id),
                            "操作平台 走道板".into(),
                            deck_spec,
                            1,
                            String::new(),
                            0.55,
                        ),
                        (
                            format!("{}_rail", att.id),
                            "操作平台 栏杆与踢脚板".into(),
                            format!("栏杆H={rail_h:.0} 踢脚板H={toe_h:.0}"),
                            1,
                            String::new(),
                            0.25,
                        ),
                        (
                            format!("{}_brackets", att.id),
                            "操作平台 支撑托架".into(),
                            format!("宽W={width:.0} 配托架"),
                            brk_cnt,
                            String::new(),
                            0.20,
                        ),
                    ];
                    push_weighted_subparts(
                        &mut rows,
                        &mut next_no,
                        "附件",
                        std_str,
                        &mat,
                        total_kg,
                        parts,
                    );
                }
                "ladder" => {
                    let len = att
                        .params
                        .get("ladder_length_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(3600.0);
                    let width = att
                        .params
                        .get("ladder_width_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(450.0);
                    let rung_cnt = att
                        .params
                        .get("rung_count")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(((len / 300.0).ceil() as u64).max(1)) as u32;
                    let with_cage = att
                        .params
                        .get("with_cage")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    let std_str = att
                        .params
                        .get("standard")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or("GB 4053.1-2025");
                    let total_kg = round2(
                        att.params
                            .get("mass_kg")
                            .and_then(|v| v.as_f64())
                            .unwrap_or_else(|| mass::attachment_mass_kg(att)),
                    );
                    let mut parts = vec![
                        (
                            format!("{}_frame", att.id),
                            "钢直梯 梯梁与踏棍".into(),
                            format!("L={len:.0} 宽{width:.0} ({rung_cnt}踏棍)"),
                            1,
                            String::new(),
                            if with_cage { 0.55 } else { 0.80 },
                        ),
                        (
                            format!("{}_ties", att.id),
                            "钢直梯 固定撑脚".into(),
                            format!("间距约1500 L={len:.0}"),
                            ((len / 1500.0).ceil() as u32).max(2),
                            String::new(),
                            if with_cage { 0.15 } else { 0.20 },
                        ),
                    ];
                    if with_cage {
                        parts.push((
                            format!("{}_cage", att.id),
                            "钢直梯 安全护笼".into(),
                            format!("L={len:.0} 竖筋+水平环"),
                            1,
                            String::new(),
                            0.30,
                        ));
                    }
                    push_weighted_subparts(
                        &mut rows,
                        &mut next_no,
                        "附件",
                        std_str,
                        &mat,
                        total_kg,
                        parts,
                    );
                }
                other => {
                    let std_str = att
                        .params
                        .get("standard")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or("GB/T 150-2024");
                    let kg = round2(
                        att.params
                            .get("mass_kg")
                            .and_then(|v| v.as_f64())
                            .unwrap_or_else(|| mass::attachment_mass_kg(att)),
                    );
                    let (cn_name, spec_str) = match other {
                        "nameplate" => (
                            "铭牌及支架".to_string(),
                            format!(
                                "140×100 H={:.0}",
                                att.params.get("standoff_mm").and_then(|v| v.as_f64()).unwrap_or(100.0)
                            ),
                        ),
                        "earthing_lug" => ("接地耳".to_string(), "50×50×8 (Ø12孔)".to_string()),
                        "sight_glass" => {
                            let dn = att.params.get("dn").and_then(|v| v.as_f64()).unwrap_or(80.0);
                            let rat = att.params.get("rating").and_then(|v| v.as_str()).unwrap_or("");
                            let spec_txt = if rat.is_empty() {
                                format!("DN{dn:.0}")
                            } else {
                                format!("DN{dn:.0} {rat}")
                            };
                            ("带颈视镜".to_string(), spec_txt)
                        }
                        "level_gauge" => (
                            "液位计".to_string(),
                            format!(
                                "L={:.0} DN{:.0}",
                                att.params.get("center_distance_mm").and_then(|v| v.as_f64()).unwrap_or(800.0),
                                att.params.get("dn").and_then(|v| v.as_f64()).unwrap_or(20.0)
                            ),
                        ),
                        "safety_valve" => (
                            "弹簧安全阀".to_string(),
                            format!(
                                "DN{:.0} PN{}",
                                att.params.get("dn").and_then(|v| v.as_f64()).unwrap_or(50.0),
                                att.params.get("pn_bar").and_then(|v| v.as_i64()).unwrap_or(16)
                            ),
                        ),
                        "rupture_disc" => (
                            "爆破片安全装置".to_string(),
                            format!(
                                "DN{:.0} PN{} H={:.0}",
                                att.params.get("dn").and_then(|v| v.as_f64()).unwrap_or(80.0),
                                att.params.get("pn_bar").and_then(|v| v.as_i64()).unwrap_or(16),
                                att.params
                                    .get("holder_height_mm")
                                    .and_then(|v| v.as_f64())
                                    .unwrap_or(54.0)
                            ),
                        ),
                        "breather_valve" => (
                            "呼吸阀".to_string(),
                            format!(
                                "DN{:.0}",
                                att.params.get("dn").and_then(|v| v.as_f64()).unwrap_or(100.0)
                            ),
                        ),
                        "flame_arrestor" => (
                            "阻火器".to_string(),
                            format!(
                                "DN{:.0}",
                                att.params.get("dn").and_then(|v| v.as_f64()).unwrap_or(100.0)
                            ),
                        ),
                        "elbow" => {
                            let rk = att
                                .params
                                .get("elbow_radius_kind")
                                .and_then(|v| v.as_str())
                                .unwrap_or("LR");
                            let rk_cn = if rk.eq_ignore_ascii_case("SR") {
                                "90°短半径(SR)"
                            } else {
                                "90°长半径(LR)"
                            };
                            (
                                "90°对焊弯头".to_string(),
                                format!(
                                    "{rk_cn} DN{:.0} Φ{:.1}×{:.1} R={:.0}",
                                    att.params.get("dn").and_then(|v| v.as_f64()).unwrap_or(100.0),
                                    att.params
                                        .get("pipe_od_mm")
                                        .and_then(|v| v.as_f64())
                                        .unwrap_or(114.3),
                                    att.params
                                        .get("wall_thickness_mm")
                                        .and_then(|v| v.as_f64())
                                        .unwrap_or(6.0),
                                    att.params
                                        .get("bend_radius_mm")
                                        .and_then(|v| v.as_f64())
                                        .unwrap_or(152.0)
                                ),
                            )
                        }
                        "tee" => (
                            "对焊等径三通".to_string(),
                            format!(
                                "等径三通 DN{:.0} Φ{:.1}×{:.1} C={:.0}",
                                att.params.get("dn").and_then(|v| v.as_f64()).unwrap_or(100.0),
                                att.params
                                    .get("pipe_od_mm")
                                    .and_then(|v| v.as_f64())
                                    .unwrap_or(114.3),
                                att.params
                                    .get("wall_thickness_mm")
                                    .and_then(|v| v.as_f64())
                                    .unwrap_or(6.0),
                                att.params
                                    .get("center_to_end_c_mm")
                                    .and_then(|v| v.as_f64())
                                    .unwrap_or(105.0)
                            ),
                        ),
                        "reducer" => (
                            "对焊同心异径管".to_string(),
                            format!(
                                "同心异径管 DN{:.0}×DN{:.0} Φ{:.1}→{:.1}×{:.1} H={:.0}",
                                att.params.get("dn").and_then(|v| v.as_f64()).unwrap_or(150.0),
                                att.params
                                    .get("small_dn")
                                    .and_then(|v| v.as_f64())
                                    .unwrap_or(100.0),
                                att.params
                                    .get("large_od_mm")
                                    .and_then(|v| v.as_f64())
                                    .unwrap_or(168.3),
                                att.params
                                    .get("small_od_mm")
                                    .and_then(|v| v.as_f64())
                                    .unwrap_or(114.3),
                                att.params
                                    .get("wall_thickness_mm")
                                    .and_then(|v| v.as_f64())
                                    .unwrap_or(7.0),
                                att.params
                                    .get("length_h_mm")
                                    .and_then(|v| v.as_f64())
                                    .unwrap_or(140.0)
                            ),
                        ),
                        "pipe_cap" => (
                            "钢制对焊管帽".to_string(),
                            format!(
                                "对焊管帽 DN{:.0} Φ{:.1}×{:.1} E={:.0}",
                                att.params.get("dn").and_then(|v| v.as_f64()).unwrap_or(100.0),
                                att.params
                                    .get("pipe_od_mm")
                                    .and_then(|v| v.as_f64())
                                    .unwrap_or(114.3),
                                att.params
                                    .get("wall_thickness_mm")
                                    .and_then(|v| v.as_f64())
                                    .unwrap_or(6.0),
                                att.params
                                    .get("length_e_mm")
                                    .and_then(|v| v.as_f64())
                                    .unwrap_or(64.0)
                            ),
                        ),
                        "spectacle_blind" => (
                            "8字盲板".to_string(),
                            format!(
                                "DN{:.0} PN{} Ø{:.0}×t{:.0} A={:.0}",
                                att.params.get("dn").and_then(|v| v.as_f64()).unwrap_or(100.0),
                                att.params.get("pn_bar").and_then(|v| v.as_i64()).unwrap_or(16),
                                att.params
                                    .get("outer_d_mm")
                                    .and_then(|v| v.as_f64())
                                    .unwrap_or(162.0),
                                att.params
                                    .get("thickness_t_mm")
                                    .and_then(|v| v.as_f64())
                                    .unwrap_or(10.0),
                                att.params
                                    .get("center_dist_a_mm")
                                    .and_then(|v| v.as_f64())
                                    .unwrap_or(180.0)
                            ),
                        ),
                        "steel_beam" => (
                            format!(
                                "热轧{}",
                                att.params
                                    .get("steel_category")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("型钢")
                            ),
                            format!(
                                "{} L={:.0} ({:.2}kg/m)",
                                att.params
                                    .get("steel_designation")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("[10"),
                                att.params
                                    .get("beam_length_mm")
                                    .and_then(|v| v.as_f64())
                                    .unwrap_or(1000.0),
                                att.params
                                    .get("weight_kg_per_m")
                                    .and_then(|v| v.as_f64())
                                    .unwrap_or(10.01)
                            ),
                        ),
                        "demister" => (
                            "丝网除沫器".to_string(),
                            format!(
                                "Ø{:.0}×H{:.0}",
                                att.params
                                    .get("diameter_mm")
                                    .and_then(|v| v.as_f64())
                                    .unwrap_or(0.0),
                                att.params
                                    .get("height_mm")
                                    .and_then(|v| v.as_f64())
                                    .unwrap_or(150.0)
                            ),
                        ),
                        "impingement_plate" => (
                            "防冲板".to_string(),
                            format!(
                                "Ø{:.0}×δ{:.0}",
                                att.params
                                    .get("diameter_mm")
                                    .and_then(|v| v.as_f64())
                                    .unwrap_or(0.0),
                                att.params
                                    .get("thickness_mm")
                                    .and_then(|v| v.as_f64())
                                    .unwrap_or(6.0)
                            ),
                        ),
                        "vortex_breaker" => (
                            "防涡板".to_string(),
                            format!(
                                "Ø{:.0}×H{:.0}",
                                att.params
                                    .get("diameter_mm")
                                    .and_then(|v| v.as_f64())
                                    .unwrap_or(0.0),
                                att.params
                                    .get("height_mm")
                                    .and_then(|v| v.as_f64())
                                    .unwrap_or(100.0)
                            ),
                        ),
                        "packing_support" => (
                            "填料支撑格栅".to_string(),
                            format!(
                                "Ø{:.0}×H{:.0}",
                                att.params
                                    .get("diameter_mm")
                                    .and_then(|v| v.as_f64())
                                    .unwrap_or(0.0),
                                att.params
                                    .get("height_mm")
                                    .and_then(|v| v.as_f64())
                                    .unwrap_or(40.0)
                            ),
                        ),
                        "insulation_ring" => (
                            "保温支撑圈".to_string(),
                            format!(
                                "宽{:.0}×δ{:.0}",
                                att.params
                                    .get("ring_width_mm")
                                    .and_then(|v| v.as_f64())
                                    .unwrap_or(65.0),
                                att.params
                                    .get("thickness_mm")
                                    .and_then(|v| v.as_f64())
                                    .unwrap_or(6.0)
                            ),
                        ),
                        _ => (other.to_string(), "—".to_string()),
                    };
                    let category = if matches!(
                        other,
                        "demister" | "impingement_plate" | "vortex_breaker" | "packing_support"
                    ) {
                        "内件"
                    } else {
                        "附件"
                    };
                    rows.push(BomRow {
                        item_no: next_no,
                        id: att.id.clone(),
                        category: category.into(),
                        name: cn_name,
                        spec: spec_str,
                        standard: std_str.into(),
                        material: mat,
                        qty: 1,
                        unit_mass_kg: kg,
                        total_mass_kg: kg,
                        blank_note: String::new(),
                    });
                    next_no += 1;
                }
            }
        }
    }

    let total_metal_kg = round2(rows.iter().map(|r| r.total_mass_kg).sum());
    let vol_m3 = round3(panel::vessel_volume_m3(doc));
    let water_kg = round2(vol_m3 * 1000.0);
    let hydro_total_kg = round2(total_metal_kg + water_kg);

    let mut csv_lines =
        vec!["序号,编号,类别,名称,规格,标准号,材质,数量,单重(kg),总重(kg),下料/备注".to_string()];
    let mut md_lines = vec![
        "| 序号 | 类别 | 名称 | 规格 | 标准号 | 材质 | 数量 | 总重(kg) | 备注 |".to_string(),
        "| ---: | :--- | :--- | :--- | :--- | :--- | ---: | ---: | :--- |".to_string(),
    ];
    for r in &rows {
        csv_lines.push(format!(
            "{},{},{},{},{},{},{},{},{:.2},{:.2},{}",
            r.item_no,
            csv_escape(&r.id),
            csv_escape(&r.category),
            csv_escape(&r.name),
            csv_escape(&r.spec),
            csv_escape(&r.standard),
            csv_escape(&r.material),
            r.qty,
            r.unit_mass_kg,
            r.total_mass_kg,
            csv_escape(&r.blank_note),
        ));
        md_lines.push(format!(
            "| {} | {} | {} | {} | {} | {} | {} | {:.2} | {} |",
            r.item_no,
            r.category,
            r.name,
            r.spec,
            r.standard,
            r.material,
            r.qty,
            r.total_mass_kg,
            r.blank_note,
        ));
    }

    json!({
        "ok": true,
        "vessel_tag": doc.tech_spec.vessel_tag,
        "vessel_name": doc.tech_spec.vessel_name,
        "design_code": doc.tech_spec.design_code,
        "vessel_category": doc.tech_spec.vessel_category,
        "vessel_category_label": tech_spec::category_label(&doc.tech_spec.vessel_category),
        "row_count": rows.len(),
        "total_metal_kg": total_metal_kg,
        "volume_m3": vol_m3,
        "water_fill_kg": water_kg,
        "hydro_total_kg": hydro_total_kg,
        "rows": rows,
        "csv": csv_lines.join("\n"),
        "markdown": md_lines.join("\n"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::Attachment;

    #[test]
    fn internal_components_export_chinese_names_and_positive_mass() {
        let mut doc = Document::default();
        let a = doc.assembly_mut();
        for (id, kind, params) in [
            ("dem_1", "demister", json!({ "diameter_mm": 1390.0, "height_mm": 150.0 })),
            ("imp_1", "impingement_plate", json!({ "diameter_mm": 300.0, "thickness_mm": 6.0 })),
            ("vor_1", "vortex_breaker", json!({ "diameter_mm": 200.0, "height_mm": 100.0 })),
            ("pkg_1", "packing_support", json!({ "diameter_mm": 1388.0, "height_mm": 40.0 })),
            ("ins_1", "insulation_ring", json!({ "ring_width_mm": 65.0, "thickness_mm": 6.0, "mass_kg": 12.5 })),
        ] {
            a.attachments.push(Attachment {
                id: id.into(),
                kind: kind.into(),
                parent_id: None,
                component: None,
                params: params.as_object().cloned().unwrap(),
                extra: serde_json::Map::new(),
            });
        }

        let bom = build_bom(&doc, false);
        let rows = bom["rows"].as_array().unwrap();
        let find = |id: &str| rows.iter().find(|r| r["id"] == id).unwrap();

        assert_eq!(find("dem_1")["category"], "内件");
        assert_eq!(find("dem_1")["name"], "丝网除沫器");
        assert_eq!(find("dem_1")["spec"], "Ø1390×H150");
        assert!(find("dem_1")["total_mass_kg"].as_f64().unwrap() > 0.0);

        assert_eq!(find("imp_1")["category"], "内件");
        assert_eq!(find("imp_1")["name"], "防冲板");
        assert_eq!(find("imp_1")["spec"], "Ø300×δ6");
        assert!(find("imp_1")["total_mass_kg"].as_f64().unwrap() > 0.0);

        assert_eq!(find("vor_1")["category"], "内件");
        assert_eq!(find("vor_1")["name"], "防涡板");
        assert_eq!(find("vor_1")["spec"], "Ø200×H100");
        assert!(find("vor_1")["total_mass_kg"].as_f64().unwrap() > 0.0);

        assert_eq!(find("pkg_1")["category"], "内件");
        assert_eq!(find("pkg_1")["name"], "填料支撑格栅");
        assert_eq!(find("pkg_1")["spec"], "Ø1388×H40");
        assert!(find("pkg_1")["total_mass_kg"].as_f64().unwrap() > 0.0);

        assert_eq!(find("ins_1")["category"], "附件");
        assert_eq!(find("ins_1")["name"], "保温支撑圈");
        assert_eq!(find("ins_1")["spec"], "宽65×δ6");
        assert_eq!(find("ins_1")["total_mass_kg"].as_f64().unwrap(), 12.5);
    }

    #[test]
    fn saddle_bom_splits_chinese_subparts_and_preserves_total_mass() {
        let mut doc = Document::default();
        let a = doc.assembly_mut();
        a.attachments.push(Attachment {
            id: "saddle_bi".into(),
            kind: "saddle".into(),
            parent_id: None,
            component: None,
            params: json!({
                "saddle_type": "BI",
                "end_kind": "sliding",
                "shell_od_mm": 2428.0,
                "center_height_mm": 1498.0,
                "saddle_width_mm": 240.0,
                "base_width_mm": 2020.0,
                "base_plate_thickness_mm": 20.0,
                "web_thickness_mm": 16.0,
                "rib_count": 6,
                "rib_width_mm": 110.0,
                "rib_bottom_width_mm": 180.0,
                "rib_thickness_mm": 12.0,
                "with_wear_plate": true,
                "wear_width_mm": 320.0,
                "wear_plate_thickness_mm": 12.0,
                "wrap_angle_deg": 120.0,
                "wear_plate_wrap_angle_deg": 132.0,
                "bolt_hole_mm": 30.0,
                "bolt_slot_len_mm": 80.0,
                "geometry_mass_kg": 436.11
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: serde_json::Map::new(),
        });
        a.attachments.push(Attachment {
            id: "saddle_biii".into(),
            kind: "saddle".into(),
            parent_id: None,
            component: None,
            params: json!({
                "saddle_type": "BIII",
                "end_kind": "fixed",
                "shell_od_mm": 616.0,
                "center_height_mm": 480.0,
                "saddle_width_mm": 180.0,
                "base_width_mm": 540.0,
                "base_plate_thickness_mm": 14.0,
                "web_thickness_mm": 10.0,
                "rib_count": 2,
                "with_wear_plate": false,
                "geometry_mass_kg": 80.0
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: serde_json::Map::new(),
        });

        let bom = build_bom(&doc, false);
        let rows = bom["rows"].as_array().unwrap();
        let bi_rows: Vec<_> = rows
            .iter()
            .filter(|r| r["id"].as_str().unwrap().starts_with("saddle_bi_"))
            .collect();
        assert_eq!(bi_rows.len(), 4);
        assert_eq!(bi_rows[0]["name"], "鞍式支座 BI(滑动) 底板");
        assert!(bi_rows[0]["spec"].as_str().unwrap().contains("长圆孔"));
        assert_eq!(bi_rows[1]["name"], "鞍式支座 BI(滑动) 腹板");
        assert_eq!(bi_rows[2]["name"], "鞍式支座 BI(滑动) 筋板");
        assert_eq!(bi_rows[2]["qty"], 6);
        assert_eq!(bi_rows[3]["name"], "鞍式支座 BI(滑动) 垫板");
        let bi_sum: f64 = bi_rows
            .iter()
            .map(|r| r["total_mass_kg"].as_f64().unwrap())
            .sum();
        assert!((bi_sum - 436.11).abs() < 0.02, "BI 子部件总重={bi_sum}");

        let biii_rows: Vec<_> = rows
            .iter()
            .filter(|r| r["id"].as_str().unwrap().starts_with("saddle_biii_"))
            .collect();
        assert_eq!(biii_rows.len(), 3, "BIII 无垫板不应输出垫板行");
        let biii_sum: f64 = biii_rows
            .iter()
            .map(|r| r["total_mass_kg"].as_f64().unwrap())
            .sum();
        assert!((biii_sum - 80.0).abs() < 0.02, "BIII 子部件总重={biii_sum}");
    }

    #[test]
    fn standard_assemblies_split_chinese_subparts_and_preserve_mass() {
        let mut doc = Document::default();
        let a = doc.assembly_mut();
        for (id, kind, params) in [
            (
                "sk_1",
                "vertical_support",
                json!({
                    "support_type": "skirt",
                    "shell_od_mm": 1624.0,
                    "skirt_length_mm": 2000.0,
                    "skirt_thickness_mm": 12.0,
                    "base_ring_width_mm": 150.0,
                    "base_ring_thickness_mm": 24.0,
                    "cap_thickness_mm": 20.0,
                    "chair_height_mm": 260.0,
                    "anchor_bolt_count": 8,
                    "anchor_bolt_spec": "M30",
                    "pad_thickness_mm": 16.0,
                    "pad_width_mm": 110.0,
                    "pad_length_mm": 120.0,
                    "with_access_hole": true,
                    "geometry_mass_kg": 1200.0
                }),
            ),
            (
                "lg_1",
                "vertical_support",
                json!({
                    "support_type": "leg",
                    "leg_type": "BN",
                    "di_mm": 1200.0,
                    "count": 4,
                    "leg_length_mm": 1000.0,
                    "with_pad": true,
                    "geometry_mass_kg": 160.0
                }),
            ),
            (
                "er_1",
                "vertical_support",
                json!({
                    "support_type": "ear_lug",
                    "ear_model": "B6",
                    "count": 4,
                    "geometry_mass_kg": 200.0
                }),
            ),
            (
                "br_1",
                "vertical_support",
                json!({
                    "support_type": "bracket",
                    "bracket_model": "A3",
                    "di_mm": 1600.0,
                    "count": 4,
                    "geometry_mass_kg": 180.0
                }),
            ),
            (
                "rr_1",
                "vertical_support",
                json!({
                    "support_type": "rigid_ring",
                    "ring_series": "A",
                    "di_mm": 2000.0,
                    "geometry_mass_kg": 400.0
                }),
            ),
            (
                "lug_sp",
                "lifting_lug",
                json!({
                    "lug_style": "SP",
                    "load_ton": 10.0,
                    "geometry_mass_kg": 25.0
                }),
            ),
            (
                "lug_ax",
                "lifting_lug",
                json!({
                    "lug_style": "AX",
                    "ax_spec_code": "AX-10",
                    "load_ton": 10.0,
                    "pipe_od_mm": 140.0,
                    "length_l_mm": 200.0,
                    "geometry_mass_kg": 35.0
                }),
            ),
            (
                "plat_1",
                "platform",
                json!({
                    "platform_width_mm": 800.0,
                    "platform_arc_deg": 180.0,
                    "platform_area_m2": 3.5,
                    "rail_height_mm": 1050.0,
                    "toeboard_height_mm": 100.0,
                    "bracket_count": 4,
                    "mass_kg": 320.0
                }),
            ),
            (
                "lad_1",
                "ladder",
                json!({
                    "ladder_length_mm": 4500.0,
                    "ladder_width_mm": 450.0,
                    "rung_count": 15,
                    "with_cage": true,
                    "mass_kg": 150.0
                }),
            ),
        ] {
            a.attachments.push(Attachment {
                id: id.into(),
                kind: kind.into(),
                parent_id: None,
                component: None,
                params: params.as_object().cloned().unwrap(),
                extra: serde_json::Map::new(),
            });
        }

        let bom = build_bom(&doc, false);
        let rows = bom["rows"].as_array().unwrap();
        let atts = &doc.assembly().unwrap().attachments;
        let check = |id: &str, expected_len: usize| {
            let prefix = format!("{id}_");
            let att = atts.iter().find(|t| t.id == id).unwrap();
            let expected_mass = round2(
                att.params
                    .get("mass_kg")
                    .and_then(|v| v.as_f64())
                    .unwrap_or_else(|| mass::attachment_mass_kg(att)),
            );
            let group: Vec<_> = rows
                .iter()
                .filter(|r| r["id"].as_str().unwrap().starts_with(&prefix))
                .collect();
            assert_eq!(group.len(), expected_len, "{prefix} 行数不符: {group:?}");
            let sum: f64 = group
                .iter()
                .map(|r| r["total_mass_kg"].as_f64().unwrap())
                .sum();
            assert!(
                (sum - expected_mass).abs() < 0.02,
                "{prefix} 总重={sum}, 预期={expected_mass}"
            );
            for r in &group {
                let name = r["name"].as_str().unwrap();
                assert!(
                    name.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)),
                    "名称须含中文: {name}"
                );
            }
        };

        check("sk_1", 5);
        check("lg_1", 4);
        check("er_1", 4);
        check("br_1", 3);
        check("rr_1", 2);
        check("lug_sp", 3);
        check("lug_ax", 3);
        check("plat_1", 3);
        check("lad_1", 3);
    }

    #[test]
    fn bolt_hole_maps_to_standard_metric_stud_diameter() {
        assert_eq!(hole_to_metric_bolt_d(33.0), 30.0);
        assert_eq!(hole_to_metric_bolt_d(39.0), 36.0);
        assert_eq!(hole_to_metric_bolt_d(45.0), 42.0);
        assert_eq!(hole_to_metric_bolt_d(51.0), 48.0);
    }
}
