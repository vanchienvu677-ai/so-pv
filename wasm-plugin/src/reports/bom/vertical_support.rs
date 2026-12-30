//! 立式支座五件套（耳座/裙座/支腿/支承座/刚性环）中文子部件 BOM 展开。

use super::*;
use crate::schema::Attachment;

pub(super) fn push_vertical_support_rows(
    q: &AssemblyQuery<'_>,
    att: &Attachment,
    mat: String,
    rows: &mut Vec<BomRow>,
    next_no_out: &mut usize,
) {
    let mut next_no = *next_no_out;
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
                        rows,
                        &mut next_no,
                        "支座",
                        std_no,
                        &mat,
                        total_kg,
                        parts,
                    );
    *next_no_out = next_no;
}
