//! 人孔/手孔与管口（含配对法兰、盲板、垫片及紧固件）BOM 展开。

use super::*;
use crate::schema::Attachment;

pub(super) fn push_manhole_rows(
    att: &Attachment,
    mat: String,
    rho: f64,
    include_fasteners: bool,
    rows: &mut Vec<BomRow>,
    next_no_out: &mut usize,
) {
    let mut next_no = *next_no_out;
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
    *next_no_out = next_no;
}

pub(super) fn push_nozzle_rows(
    att: &Attachment,
    mat: String,
    rho: f64,
    include_fasteners: bool,
    rows: &mut Vec<BomRow>,
    next_no_out: &mut usize,
) {
    let mut next_no = *next_no_out;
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
                    let facing_up = facing.trim().to_ascii_uppercase();
                    let is_bl_type = flg_type.eq_ignore_ascii_case("BL");
                    let flg_dims = if with_flange && flg_od > od && flg_t > 0.0 {
                        Some(crate::catalog::flange_dims_by_type(
                            flg_std, flg_type, rating, dn, od,
                        ))
                    } else {
                        None
                    };
                    let rf_od = att
                        .params
                        .get("rf_od_mm")
                        .or_else(|| att.params.get("flange_rf_od_mm"))
                        .and_then(|v| v.as_f64())
                        .unwrap_or_else(|| flg_dims.as_ref().map(|d| d.rf_od_mm).unwrap_or(0.0));
                    // 密封面凸台伸出高度严格对齐 builders/nozzle.rs:265-282（FF/FM/TG/BL 为 0）
                    let rf_h = if !with_flange
                        || is_bl_type
                        || matches!(facing_up.as_str(), "FF" | "FM" | "TG")
                    {
                        0.0
                    } else if facing_up == "RF" {
                        let std_h = flg_dims.as_ref().map(|d| d.rf_height_mm).unwrap_or(0.0);
                        if std_h > 0.0 {
                            std_h
                        } else if rf_od > od + 4.0 {
                            2.0
                        } else {
                            0.0
                        }
                    } else if facing_up == "RJ" {
                        crate::catalog::rj_facing_dims(rating, dn)
                            .map(|(_, h)| h)
                            .unwrap_or(6.35)
                    } else if facing_up == "M" || facing_up == "T" {
                        crate::catalog::facing_dims(rating, dn)
                            .map(|(_, f2, _)| f2)
                            .unwrap_or(0.0)
                    } else {
                        0.0
                    };
                    let ft_u = flg_type.to_ascii_uppercase();
                    let has_hub = with_flange
                        && flg_od > od
                        && flg_t > 0.0
                        && !is_bl_type
                        && matches!(ft_u.as_str(), "WN" | "SO" | "SW" | "LWN");
                    let hub_od = if has_hub {
                        att.params
                            .get("hub_od_mm")
                            .and_then(|v| v.as_f64())
                            .filter(|&v| v > 0.0)
                            .unwrap_or_else(|| flg_dims.as_ref().map(|d| d.hub_od_mm).unwrap_or(0.0))
                    } else {
                        0.0
                    };
                    let raw_hub_len = if has_hub {
                        att.params
                            .get("hub_len_mm")
                            .and_then(|v| v.as_f64())
                            .filter(|&v| v > 0.0)
                            .unwrap_or_else(|| {
                                flg_dims.as_ref().map(|d| d.hub_height_mm).unwrap_or(0.0)
                            })
                    } else {
                        0.0
                    };
                    let hub_len_eff = if has_hub && hub_od > od + 0.5 && raw_hub_len > 0.0 {
                        if ft_u == "SW" {
                            (raw_hub_len * 0.85).max(10.0)
                        } else {
                            raw_hub_len
                        }
                    } else {
                        0.0
                    };
                    // 接管净长扣除法兰盘厚、突面高及锥颈/台阶重叠加高度，避免与法兰行重复计重
                    let pipe_net_len = if with_flange && flg_od > od && flg_t > 0.0 {
                        let base_proj = if proj_from == "flange_face" {
                            (proj - (flg_t + rf_h)).max(0.0)
                        } else {
                            proj
                        };
                        (base_proj - hub_len_eff).max(0.0) + inner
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

                    if with_flange && flg_od > od && flg_t > 0.0 {
                        // FlangeDims.thickness_mm 不含密封面凸台高 rf_h，此处直接按 flg_t 计盘厚并另加 rf_mm3
                        let flg_area = if is_bl_type {
                            (flg_od * 0.5).powi(2)
                        } else {
                            ((flg_od * 0.5).powi(2) - r_i * r_i).max(0.0)
                        };
                        let rf_mm3 = if rf_h > 0.0 && rf_od > r_i * 2.0 {
                            PI * ((rf_od * 0.5).powi(2) - r_i * r_i).max(0.0) * rf_h
                        } else {
                            0.0
                        };
                        let hub_mm3 = if hub_len_eff > 0.0 {
                            let r2 = hub_od * 0.5;
                            if ft_u == "SO" || ft_u == "SW" {
                                // SO/SW 几何为直圆柱台阶颈
                                (PI * (r2 * r2 - r_i * r_i) * hub_len_eff).max(0.0)
                            } else {
                                // WN/LWN 几何为圆台锥颈
                                let r1 = od * 0.5;
                                (PI * hub_len_eff / 3.0 * (r1 * r1 + r1 * r2 + r2 * r2)
                                    - PI * r_i * r_i * hub_len_eff)
                                    .max(0.0)
                            }
                        } else {
                            0.0
                        };
                        let flg_kg = round2((PI * flg_area * flg_t + rf_mm3 + hub_mm3) * 1e-9 * rho);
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
    *next_no_out = next_no;
}
