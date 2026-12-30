//! 设备零部件明细表（BOM）生成。

use super::format::{csv_escape, hex_nut_mass_kg, round2, round3, BomRow};
use crate::catalog;
use crate::mass;
use crate::panel;
use crate::query::{main_di_tn, AssemblyQuery};
use crate::schema::{Document, MainComponent};
use crate::tech_spec;
use serde_json::{json, Value};

mod mains;
mod nozzle_manhole;
mod vertical_support;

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

    if q.assembly().is_some() {
        mains::push_main_rows(&q, &mut rows, &mut next_no);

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
                    nozzle_manhole::push_manhole_rows(att, mat, rho, include_fasteners, &mut rows, &mut next_no);
                }
                "nozzle_manhole" => {
                    nozzle_manhole::push_nozzle_rows(att, mat, rho, include_fasteners, &mut rows, &mut next_no);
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
                    let neck_h = att
                        .params
                        .get("total_height_mm")
                        .and_then(|v| v.as_f64())
                        .map(|h| (h - thk).max(0.0))
                        .unwrap_or(0.0);
                    let v_ring = PI * (r_o * r_o - r_i * r_i).max(0.0) * thk;
                    let v_neck = if neck_h > 0.0 {
                        let neck_ro = (r_i + 24.0).min(r_o);
                        PI * (neck_ro * neck_ro - r_i * r_i).max(0.0) * neck_h
                    } else {
                        0.0
                    };
                    let kg = round2((v_ring + v_neck) * 1e-9 * rho);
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
                    vertical_support::push_vertical_support_rows(&q, att, mat, &mut rows, &mut next_no);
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

    let total_gross_kg = round2(rows.iter().map(|r| r.total_mass_kg).sum());
    let total_fastener_kg = round2(
        rows.iter()
            .filter(|r| r.category == "紧固件")
            .map(|r| r.total_mass_kg)
            .sum(),
    );
    let total_non_metal_kg = round2(
        rows.iter()
            .filter(|r| matches!(r.category.as_str(), "垫片" | "防腐衬里"))
            .map(|r| r.total_mass_kg)
            .sum(),
    );
    // 金属净重不包含非金属垫片、防腐衬里及紧固件；充水总重按整台毛重 total_gross_kg 计算
    let total_metal_kg = round2((total_gross_kg - total_fastener_kg - total_non_metal_kg).max(0.0));
    let vol_m3 = round3(panel::vessel_volume_m3(doc));
    let water_kg = round2(vol_m3 * 1000.0);
    let hydro_total_kg = round2(total_gross_kg + water_kg);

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
        "total_fastener_kg": total_fastener_kg,
        "total_non_metal_kg": total_non_metal_kg,
        "total_gross_kg": total_gross_kg,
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

    #[test]
    fn bom_separates_metal_fastener_and_non_metal_masses() {
        let mut doc = Document::default();
        let a = doc.assembly_mut();
        a.main_components.push(MainComponent {
            id: "sh_1".into(),
            kind: "shell".into(),
            component: "筒节".into(),
            params: json!({
                "diameter_mm": 1200.0,
                "nominal_thickness_mm": 10.0,
                "length_mm": 2000.0,
                "material": "Q345R"
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: serde_json::Map::new(),
        });
        a.attachments.push(Attachment {
            id: "noz_1".into(),
            kind: "nozzle_manhole".into(),
            parent_id: Some("sh_1".into()),
            component: None,
            params: json!({
                "tag": "N1",
                "dn": 100.0,
                "pipe_od_mm": 114.3,
                "pipe_thickness_mm": 6.0,
                "with_flange": true,
                "flange_standard": "HG/T 20592-2009",
                "pressure_rating": "PN16",
                "flange_type": "WN",
                "flange_od_mm": 220.0,
                "flange_thickness_mm": 20.0,
                "projection_mm": 200.0,
                "material": "Q345R"
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: serde_json::Map::new(),
        });
        let bom = build_bom(&doc, true);
        let metal = bom["total_metal_kg"].as_f64().unwrap();
        let fast = bom["total_fastener_kg"].as_f64().unwrap();
        let non_m = bom["total_non_metal_kg"].as_f64().unwrap();
        let gross = bom["total_gross_kg"].as_f64().unwrap();
        assert!(metal > 0.0 && fast > 0.0 && non_m > 0.0);
        assert!((metal + fast + non_m - gross).abs() < 0.05);
    }
}
