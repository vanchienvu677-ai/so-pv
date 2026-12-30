//! 支座、换热器管束、附件、内件、加强圈与盘管动态表单联动。

use super::common::{bool_val, num_val, patch_parent_id, str_val};
use crate::catalog;
use crate::query::{main_di_mm, AssemblyQuery};
use crate::schema::Document;
use serde_json::{json, Map, Value};

pub(crate) fn patch_support(values: &Value, doc: Option<&Document>) -> Map<String, Value> {
    let mut out = Map::new();
    let q = AssemblyQuery::new(doc);
    let candidates = q.parent_choices(&["shell"]);
    let selected_parent_id =
        patch_parent_id(&mut out, values, &candidates, str_val(values, "parent_id"));

    let pair_mode = bool_val(values, "pair_symmetric").unwrap_or(true);
    out.insert("end_kind".into(), json!({ "visible": !pair_mode }));
    out.insert("ref_end".into(), json!({ "visible": !pair_mode }));
    if q.is_vertical() {
        out.insert(
            "saddle_type".into(),
            json!({ "hint": "提示：当前设备为立式装配，立式设备通常使用裙座/耳座/支腿" }),
        );
    }

    let total_shell_len = q.total_shell_length_mm();

    if let Some(parent) = selected_parent_id
        .as_deref()
        .and_then(|pid| candidates.iter().find(|c| c.id == pid))
    {
        let di = main_di_mm(parent);
        if di > 0.0 {
            let ri = di * 0.5;
            let shell_t = parent
                .params
                .get("nominal_thickness_mm")
                .or_else(|| parent.params.get("thickness_mm"))
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let a_max = if total_shell_len > 0.0 {
                (0.2 * total_shell_len).min(0.5 * ri)
            } else {
                0.5 * ri
            };
            let stype = str_val(values, "saddle_type").unwrap_or("BI");
            let sdims = catalog::saddle_standard_dims(di, stype);
            let with_wear = bool_val(values, "with_wear_plate")
                .unwrap_or_else(|| crate::standards::saddle::default_saddle_with_wear(stype));
            let h_mm = ri + shell_t + (if with_wear { sdims.wear_thk_mm } else { 0.0 }) + sdims.clearance_h_mm;
            out.insert(
                "a_mm".into(),
                json!({
                    "hint": format!(
                        "NB/T 47065.1-2018 推荐 A ≤ {:.0} mm；{stype} 型查表 H={:.0} · 宽 {:.0} · 底板 {:.0}×{:.0}",
                        a_max,
                        h_mm,
                        sdims.saddle_width_mm,
                        sdims.base_width_mm,
                        sdims.base_thk_mm
                    )
                }),
            );
        }
    }

    out
}

pub(crate) fn patch_tube_bundle(values: &Value, doc: Option<&Document>) -> Map<String, Value> {
    let mut out = Map::new();
    let q = AssemblyQuery::new(doc);
    let candidates = q.parent_choices(&["shell"]);
    let selected_parent_id =
        patch_parent_id(&mut out, values, &candidates, str_val(values, "parent_id"));
    let parent = selected_parent_id
        .as_deref()
        .and_then(|pid| candidates.iter().find(|c| c.id == pid));
    let shell_di = parent.map(|c| main_di_mm(c)).filter(|&d| d > 0.0);
    let shell_len = parent
        .and_then(|c| c.params.get("length_mm").and_then(|v| v.as_f64()))
        .filter(|&l| l > 0.0);

    let tube_od = num_val(values, "tube_od_mm").unwrap_or(25.0);
    if let Some(rec) = crate::standards::data::hx_data::find_gb151_tube_pitch(tube_od) {
        out.insert(
            "tube_pitch_mm".into(),
            json!({
                "default": rec.min_pitch_mm,
                "hint": format!(
                    "GB/T 151-2026 Φ{:.0} 最小中心距 {:.0} mm · U 形管最小弯曲半径 {:.0} mm",
                    rec.tube_od_mm, rec.min_pitch_mm, rec.u_bend_min_radius_mm
                )
            }),
        );
    }

    let ts_style = str_val(values, "tubesheet_style").unwrap_or("non_flanged");
    let is_flanged = ts_style.eq_ignore_ascii_case("flanged");
    out.insert("flange_pn_mpa".into(), json!({ "visible": is_flanged }));
    let default_proj = crate::builders::tube_bundle::gb151_default_tube_projection_mm(tube_od);
    out.insert(
        "tube_projection_mm".into(),
        json!({
            "default": default_proj,
            "hint": format!(
                "GB/T 151-2026 表 7-27：Φ{tube_od:.0} 默认伸出 {default_proj:.0} mm（平齐焊填 0，上限 5 mm）"
            )
        }),
    );

    if let Some(di) = shell_di {
        if is_flanged {
            let pn = num_val(values, "flange_pn_mpa").unwrap_or(1.6);
            let shell_t = parent
                .and_then(|c| c.params.get("nominal_thickness_mm").and_then(|v| v.as_f64()))
                .unwrap_or(10.0);
            let (od, bc, bh, bn) =
                crate::builders::tube_bundle::flanged_tubesheet_spec(di, shell_t, pn);
            out.insert(
                "flange_pn_mpa".into(),
                json!({
                    "visible": true,
                    "hint": format!(
                        "GB/T 151-2026 图 L-1 兼作法兰管板（DN{di:.0} PN{pn}）：外径 Ø{od:.0} · 螺栓圆 Ø{bc:.0} · {bn}×Ø{bh:.0}"
                    )
                }),
            );
        }
        let span = match (num_val(values, "baffle_count"), shell_len) {
            (Some(n), Some(l)) if n >= 1.0 => l / (n + 1.0),
            _ => (di * 0.5).clamp(200.0, 1200.0),
        };
        if let Some(bt) = crate::standards::data::hx_data::gb151_baffle_min_thickness_mm(di, span) {
            out.insert(
                "baffle_thickness_mm".into(),
                json!({
                    "default": bt,
                    "hint": format!(
                        "GB/T 151-2026 壳径 DN{di:.0} · 跨距 {span:.0} mm → 最小折流板厚 {bt:.0} mm"
                    )
                }),
            );
        }
        if let Some(tr) = crate::standards::data::hx_data::find_gb151_tie_rod(tube_od, di) {
            out.insert(
                "tube_od_mm".into(),
                json!({
                    "hint": format!(
                        "GB/T 151-2026 推荐拉杆 Ø{:.0} × 不少于 {} 根（壳径 DN{di:.0}）",
                        tr.tie_rod_dia_mm, tr.min_count
                    )
                }),
            );
        }
    }
    out
}

pub(crate) fn patch_vertical_support(values: &Value, doc: Option<&Document>) -> Map<String, Value> {
    let mut out = Map::new();
    let q = AssemblyQuery::new(doc);
    let candidates = q.parent_choices(&["shell"]);
    let selected_parent_id =
        patch_parent_id(&mut out, values, &candidates, str_val(values, "parent_id"));
    let shell_di = selected_parent_id
        .as_deref()
        .and_then(|pid| candidates.iter().find(|c| c.id == pid))
        .map(|c| main_di_mm(c))
        .filter(|&d| d > 0.0);

    let stype = str_val(values, "support_type").unwrap_or("ear_lug");
    let is_ear = stype == "ear_lug";
    let is_skirt = stype == "skirt";
    let is_leg = stype == "leg";
    let is_bracket = stype == "bracket";
    let is_ring = stype == "rigid_ring";
    out.insert("ear_model".into(), json!({ "visible": is_ear }));
    for k in [
        "skirt_length_mm",
        "skirt_thickness_mm",
        "base_ring_width_mm",
        "base_ring_thickness_mm",
        "anchor_bolt_count",
        "with_access_hole",
    ] {
        out.insert(k.into(), json!({ "visible": is_skirt }));
    }
    for k in ["leg_type", "leg_od_mm", "leg_length_mm"] {
        out.insert(k.into(), json!({ "visible": is_leg }));
    }
    out.insert("bracket_model".into(), json!({ "visible": is_bracket }));
    out.insert("ring_series".into(), json!({ "visible": is_ring }));
    for k in ["count", "start_angle_deg"] {
        out.insert(k.into(), json!({ "visible": is_ear || is_leg || is_bracket }));
    }
    out.insert(
        "direction".into(),
        json!({ "visible": is_skirt || is_leg || is_bracket }),
    );
    for k in ["axial_pos_mm", "axial_ref"] {
        out.insert(k.into(), json!({ "visible": is_ear || is_ring }));
    }
    if let Some(di) = shell_di {
        if stype == "rigid_ring" {
            let series = str_val(values, "ring_series").unwrap_or("A");
            let dims = crate::standards::data::parts_ext_data::ring_support_dims(series, di);
            out.insert(
                "ring_series".into(),
                json!({
                    "hint": format!(
                        "NB/T 47065.5-2018 {series}型 DN{di:.0}：环宽 {:.0} · 高 {:.0} · 厚 {:.0} · {} 耳 / M{} · 约 {:.0} kg",
                        dims.ring_width_mm, dims.height_h_mm, dims.ring_thk_mm, dims.ear_count, dims.bolt_dia_mm, dims.mass_kg
                    )
                }),
            );
        } else {
            let hint = match stype {
                "skirt" => {
                    let bspec = if di <= 1200.0 {
                        "M24"
                    } else if di <= 1800.0 {
                        "M30"
                    } else if di <= 2400.0 {
                        "M36"
                    } else {
                        "M42"
                    };
                    if let Some(ch) = crate::standards::data::process_rules_data::find_skirt_chair_dim(bspec) {
                        format!(
                            "NB/T 47041-2014 裙座（DN{di:.0}）：推荐地脚螺栓 {} · 座高 {:.0} · 底环厚 {:.0} · 筋板厚 {:.0} mm",
                            ch.bolt_spec, ch.height_a_mm, ch.base_ring_ref_thk_mm, ch.rib_thickness_mm
                        )
                    } else {
                        format!("HG/T 20582-2020 / NB/T 47041-2014 裙座（DN{di:.0}），推荐与筒体外径齐平并配检查孔/排气孔")
                    }
                }
                "leg" => format!("NB/T 47065.2-2018 腿式支座（DN{di:.0}），常用 3~4 腿配垫板"),
                "bracket" => format!("NB/T 47065.4-2018 支承式支座（DN{di:.0}），适用于立式小型设备"),
                _ => format!("NB/T 47065.3-2018 耳式支座（DN{di:.0}），A/B 型双筋板带螺栓孔"),
            };
            out.insert("support_type".into(), json!({ "hint": hint }));
        }
    }
    out
}

pub(crate) fn patch_accessory(values: &Value, doc: Option<&Document>) -> Map<String, Value> {
    let mut out = Map::new();
    let q = AssemblyQuery::new(doc);
    let allowed = [
        "shell",
        "elliptical_head",
        "spherical_head",
        "dished_head",
        "flat_head",
    ];
    let candidates = q.parent_choices(&allowed);
    let selected_parent_id =
        patch_parent_id(&mut out, values, &candidates, str_val(values, "parent_id"));
    let parent = selected_parent_id
        .as_deref()
        .and_then(|pid| candidates.iter().find(|c| c.id == pid));
    let parent_di = parent.map(|c| main_di_mm(c)).filter(|&d| d > 0.0);

    let atype = str_val(values, "accessory_type").unwrap_or("lifting_lug");
    let uses_dn = matches!(
        atype,
        "sight_glass"
            | "level_gauge"
            | "safety_valve"
            | "rupture_disc"
            | "breather_valve"
            | "flame_arrestor"
            | "elbow"
            | "tee"
            | "reducer"
            | "pipe_cap"
            | "spectacle_blind"
    );
    let uses_standoff = matches!(atype, "nameplate" | "platform" | "ladder");
    let mut dn_patch = Map::new();
    dn_patch.insert("visible".into(), json!(uses_dn));
    if atype == "sight_glass" {
        let sg_dns = crate::standards::spec::SIGHT_GLASS_DNS;
        dn_patch.insert("choices".into(), json!(sg_dns));
        dn_patch.insert("default".into(), json!(80.0));
        let cur_dn = num_val(values, "dn").unwrap_or(80.0);
        if !sg_dns.iter().any(|&d| (d - cur_dn).abs() < 1.0) {
            dn_patch.insert("value".into(), json!(80.0));
        }
        dn_patch.insert(
            "hint".into(),
            json!("NB/T 47017-2011 压力容器视镜标准规格：DN50 / DN80 / DN100 / DN125 / DN150 / DN200"),
        );
    }
    out.insert("dn".into(), Value::Object(dn_patch));
    out.insert("lug_style".into(), json!({
        "visible": atype == "lifting_lug",
        "hint": "HG/T 21574-2018：立式侧壁 SP 吊耳建议装于上封头切线附近以留足卸扣穿装净空，筒节中部请改用 AX/HP"
    }));
    out.insert("load_ton".into(), json!({ "visible": atype == "lifting_lug" }));
    out.insert(
        "center_distance_mm".into(),
        json!({ "visible": atype == "level_gauge" }),
    );
    out.insert(
        "pn_bar".into(),
        json!({ "visible": matches!(atype, "sight_glass" | "safety_valve" | "rupture_disc" | "spectacle_blind") }),
    );
    out.insert(
        "elbow_radius_kind".into(),
        json!({ "visible": atype == "elbow" }),
    );
    out.insert(
        "pipe_series".into(),
        json!({ "visible": matches!(atype, "elbow" | "tee" | "pipe_cap") }),
    );
    out.insert(
        "wall_thickness_mm".into(),
        json!({ "visible": matches!(atype, "elbow" | "tee" | "reducer" | "pipe_cap") }),
    );
    out.insert(
        "small_dn".into(),
        json!({ "visible": atype == "reducer" }),
    );
    out.insert(
        "steel_designation".into(),
        json!({ "visible": atype == "steel_beam" }),
    );
    out.insert(
        "beam_length_mm".into(),
        json!({ "visible": atype == "steel_beam" }),
    );
    out.insert(
        "platform_width_mm".into(),
        json!({ "visible": atype == "platform" }),
    );
    out.insert(
        "platform_arc_deg".into(),
        json!({ "visible": atype == "platform" }),
    );
    out.insert(
        "ladder_length_mm".into(),
        json!({ "visible": atype == "ladder" }),
    );
    out.insert("with_cage".into(), json!({ "visible": atype == "ladder" }));
    out.insert(
        "is_tailing".into(),
        json!({
            "visible": atype == "lifting_lug",
            "hint": "HG/T 21574-2018：勾选为溜尾吊耳，不勾选为主吊耳"
        }),
    );
    out.insert(
        "standoff_mm".into(),
        json!({
            "visible": uses_standoff,
            "default": match atype { "platform" => 50.0, "ladder" => 200.0, _ => 100.0 },
            "hint": match atype {
                "platform" => "平台内缘距筒壁保温间隙，推荐 50 mm",
                "ladder" => "GB 4053.1-2025 梯子踏棍中心距筒壁 ≥ 150 mm，推荐 200 mm",
                _ => "铭牌支架伸出高度（含保温层），推荐 100 mm",
            }
        }),
    );

    match atype {
        "platform" => {
            let w = num_val(values, "platform_width_mm").unwrap_or(800.0);
            let arc = num_val(values, "platform_arc_deg").unwrap_or(180.0);
            let di = parent_di.unwrap_or(1600.0);
            let r_in = di * 0.5 + 60.0;
            let r_ext = r_in + w;
            let area = 0.5 * (r_ext * r_ext - r_in * r_in) * arc.to_radians() * 1e-6;
            out.insert(
                "platform_width_mm".into(),
                json!({
                    "hint": format!("GB 4053.3-2025 估算平台面积 ≈ {area:.2} m² · 配 H=1050 护栏、踢脚板与下部牛腿")
                }),
            );
        }
        "ladder" => {
            let len = num_val(values, "ladder_length_mm").unwrap_or(3600.0);
            let rungs = (len / 300.0).floor().max(2.0) as usize;
            let need_cage = len > 3000.0;
            let cage_note = if need_cage {
                "梯高 > 3 m，GB 4053.1-2025 强制要求配 Ø700 安全护笼"
            } else {
                "梯高 ≤ 3 m，可不设护笼"
            };
            out.insert(
                "ladder_length_mm".into(),
                json!({ "hint": format!("梯宽 450 mm · 踏棍 {rungs} 根（步距 300 mm）· {cage_note}") }),
            );
            let mut cage_patch = Map::new();
            cage_patch.insert("visible".into(), json!(true));
            cage_patch.insert("default".into(), json!(need_cage));
            if bool_val(values, "with_cage").is_none() {
                cage_patch.insert("value".into(), json!(need_cage));
            }
            out.insert("with_cage".into(), Value::Object(cage_patch));
        }
        "safety_valve" => {
            let dn = num_val(values, "dn").unwrap_or(50.0).round() as u32;
            let pn = values.get("pn_bar").and_then(|v| v.as_u64()).unwrap_or(16) as u32;
            if let Some(sv) = crate::standards::data::fittings_safety_data::find_safety_valve(dn, pn) {
                out.insert(
                    "dn".into(),
                    json!({
                        "visible": true,
                        "hint": format!(
                            "{}：入口 DN{} × 出口 DN{} · 约 {:.1} kg",
                            sv.standard, sv.inlet_dn_mm, sv.outlet_dn_mm, sv.unit_weight_kg
                        )
                    }),
                );
            }
        }
        "rupture_disc" => {
            let dn = num_val(values, "dn").unwrap_or(80.0).round() as u32;
            let pn = values.get("pn_bar").and_then(|v| v.as_u64()).unwrap_or(16) as u32;
            if let Some(rd) = crate::standards::data::fittings_safety_data::find_rupture_disc(dn, pn) {
                out.insert(
                    "dn".into(),
                    json!({
                        "visible": true,
                        "hint": format!(
                            "{}：DN{} PN{} · 夹持器高 {:.0} mm · 约 {:.1} kg",
                            rd.standard, rd.dn_mm, rd.pn_bar, rd.holder_height_mm, rd.assembly_weight_kg
                        )
                    }),
                );
            }
        }
        "elbow" => {
            let dn = num_val(values, "dn").unwrap_or(100.0).round() as u32;
            let rk = str_val(values, "elbow_radius_kind").unwrap_or("LR");
            if let Some(eb) = crate::standards::data::fittings_safety_data::find_elbow(dn) {
                let sr_note = if eb.short_radius_a_mm > 0.0 {
                    format!("SR(1.0D) R={:.0} mm", eb.short_radius_a_mm)
                } else {
                    "无 SR 规格".to_string()
                };
                out.insert(
                    "dn".into(),
                    json!({
                        "visible": true,
                        "hint": format!(
                            "GB/T 12459-2025 DN{}：A系列 Ø{:.1} · LR(1.5D) R={:.0} mm · {}（当前 {}）",
                            eb.dn_mm, eb.od_series_i_mm, eb.long_radius_a_mm, sr_note, rk
                        )
                    }),
                );
            }
        }
        "tee" => {
            let dn = num_val(values, "dn").unwrap_or(100.0).round() as u32;
            if let Some(t) = catalog::find_tee(dn) {
                out.insert(
                    "dn".into(),
                    json!({
                        "visible": true,
                        "hint": format!(
                            "{} 表8 等径三通 DN{}：A系列 Ø{:.1} · 中心至端面 C={:.0} mm",
                            t.standard, t.dn_mm, t.od_series_i_mm, t.center_to_end_c_mm
                        )
                    }),
                );
            }
        }
        "reducer" => {
            let dn = num_val(values, "dn").unwrap_or(150.0).round() as u32;
            let sdn = num_val(values, "small_dn")
                .unwrap_or(if dn >= 150 { 100.0 } else { 50.0 })
                .round() as u32;
            if let Some(r) = catalog::find_reducer(dn, sdn) {
                out.insert(
                    "small_dn".into(),
                    json!({
                        "visible": true,
                        "hint": format!(
                            "{} 表10 同心异径管 DN{}×DN{}：Ø{:.1}→Ø{:.1} · 长度 H={:.0} mm",
                            r.standard, r.large_dn_mm, r.small_dn_mm, r.large_od_i_mm, r.small_od_i_mm, r.length_h_mm
                        )
                    }),
                );
            }
        }
        "pipe_cap" => {
            let dn = num_val(values, "dn").unwrap_or(100.0).round() as u32;
            if let Some(c) = catalog::find_pipe_cap(dn) {
                out.insert(
                    "dn".into(),
                    json!({
                        "visible": true,
                        "hint": format!(
                            "{} 表9 对焊管帽 DN{}：A系列 Ø{:.1} · 总高 E={:.0} mm",
                            c.standard, c.dn_mm, c.od_series_i_mm, c.length_e_mm
                        )
                    }),
                );
            }
        }
        "spectacle_blind" => {
            let dn = num_val(values, "dn").unwrap_or(100.0).round() as u32;
            let pn = values.get("pn_bar").and_then(|v| v.as_u64()).unwrap_or(16) as u32;
            if let Some(sb) = catalog::find_spectacle_blind(dn, pn) {
                out.insert(
                    "dn".into(),
                    json!({
                        "visible": true,
                        "hint": format!(
                            "{} 8字盲板 DN{} PN{}：外径 Ø{:.0} · 内径 Ø{:.0} · 厚 {:.0} · 中心距 A={:.0} mm · 约 {:.1} kg",
                            sb.standard, sb.dn_mm, sb.pn_bar, sb.outer_d_mm, sb.inner_d_mm, sb.thickness_t_mm, sb.center_dist_a_mm, sb.unit_weight_kg
                        )
                    }),
                );
            }
        }
        "steel_beam" => {
            let desig = str_val(values, "steel_designation").unwrap_or("[10");
            let len = num_val(values, "beam_length_mm").unwrap_or(1000.0);
            if let Some(s) = catalog::find_structural_steel(desig) {
                let est_kg = s.weight_kg_per_m * len * 1e-3;
                let cat_cn = match s.category {
                    "CHANNEL" => "槽钢",
                    "IBEAM" => "工字钢",
                    "ANGLE" => "等边角钢",
                    "HBEAM" => "H型钢",
                    other => other,
                };
                out.insert(
                    "steel_designation".into(),
                    json!({
                        "visible": true,
                        "hint": format!(
                            "{} {} {}：{:.0}×{:.0}×{:.1}×{:.1} · 米重 {:.2} kg/m · L={:.0} 约 {:.2} kg",
                            s.standard, cat_cn, s.designation, s.height_h_mm, s.width_b_mm, s.web_thk_d_mm, s.flange_thk_t_mm, s.weight_kg_per_m, len, est_kg
                        )
                    }),
                );
            }
        }
        _ => {}
    }
    out
}

pub(crate) fn patch_internal(values: &Value, doc: Option<&Document>) -> Map<String, Value> {
    let mut out = Map::new();
    let q = AssemblyQuery::new(doc);
    let candidates = q.parent_choices(&["shell"]);
    let selected_parent_id =
        patch_parent_id(&mut out, values, &candidates, str_val(values, "parent_id"));
    let parent_di = selected_parent_id
        .as_deref()
        .and_then(|pid| candidates.iter().find(|c| c.id == pid))
        .map(|c| main_di_mm(c))
        .filter(|&d| d > 0.0);

    let itype = str_val(values, "internal_type").unwrap_or("demister");
    let is_ins = itype == "insulation_ring";
    let is_lining = itype == "lining";
    let is_ring = matches!(itype, "insulation_ring" | "tray_support_ring");
    let needs_angle = matches!(itype, "impingement_plate" | "vortex_breaker");

    out.insert(
        "insulation_thickness_mm".into(),
        json!({ "visible": is_ins }),
    );
    out.insert("lining_material".into(), json!({ "visible": is_lining }));
    out.insert("lining_length_mm".into(), json!({ "visible": is_lining }));
    out.insert("lining_layers".into(), json!({ "visible": is_lining }));
    out.insert(
        "base_layer_thickness_mm".into(),
        json!({ "visible": is_lining }),
    );
    out.insert("corner_fillet_r_mm".into(), json!({ "visible": is_lining }));
    out.insert("nozzle_fillet_r_mm".into(), json!({ "visible": is_lining }));
    out.insert("cover_heads".into(), json!({ "visible": is_lining }));
    out.insert("cover_nozzles".into(), json!({ "visible": is_lining }));
    out.insert("with_vent_hole".into(), json!({ "visible": is_lining }));
    out.insert("angle_deg".into(), json!({ "visible": needs_angle }));
    out.insert(
        "diameter_mm".into(),
        json!({ "visible": !is_ring && !is_lining }),
    );
    out.insert(
        "height_mm".into(),
        json!({ "visible": !is_ring && !is_lining }),
    );
    out.insert("thickness_mm".into(), json!({ "visible": true }));

    if is_lining {
        let lcode = str_val(values, "lining_material").unwrap_or("PTFE_LINED");
        if let Some(ls) = crate::standards::data::materials_data::lookup_lining(lcode) {
            let is_rubber = crate::builders::lining::is_rubber_lining(ls.code);
            let vent_note = if ls.vent_hole_allowed {
                "允许开 Φ6 壳体通气检漏孔"
            } else {
                "红线：严禁开设 Φ6 壳体通气孔"
            };
            out.insert(
                "lining_material".into(),
                json!({
                    "hint": format!(
                        "{}（{}）：默认 δ={:.1} mm · 最高 {:.0}℃ · {}{}",
                        ls.name_cn,
                        ls.standard,
                        ls.default_thickness_mm,
                        ls.max_temp_c,
                        vent_note,
                        if is_rubber {
                            " · HG/T 20677-2013 推荐硬胶底层+软胶面层（1~2 层，总厚 3~8 mm）+全包覆+圆角≥R5"
                        } else {
                            ""
                        }
                    )
                }),
            );
            let cur_layers = values
                .get("lining_layers")
                .and_then(|v| v.as_u64())
                .unwrap_or(if is_rubber { 2 } else { 1 });
            let cur_total = num_val(values, "thickness_mm").unwrap_or(ls.default_thickness_mm);
            let default_base =
                crate::builders::lining::default_double_layer_base_mm(cur_total, is_rubber);
            let cur_base = num_val(values, "base_layer_thickness_mm")
                .unwrap_or(default_base)
                .clamp(0.5, (cur_total - 0.5).max(0.5));
            let cur_top = (cur_total - cur_base).max(0.0);

            out.insert(
                "thickness_mm".into(),
                json!({
                    "visible": true,
                    "default": ls.default_thickness_mm,
                    "hint": if is_rubber {
                        format!(
                            "衬胶总厚度 δ (mm)：HG/T 20677-2013 推荐 1~2 层、总厚 3~8 mm（常用 4mm(2+2)、5mm(3+2)、6mm(3+3)）；当前按 {:.1}+{:.1} mm 分层",
                            cur_base, cur_top
                        )
                    } else {
                        format!("{} 推荐衬厚 {:.1} mm", ls.name_cn, ls.default_thickness_mm)
                    }
                }),
            );
            out.insert(
                "lining_layers".into(),
                json!({
                    "visible": true,
                    "default": if is_rubber { 2 } else { 1 },
                    "hint": if is_rubber {
                        "HG/T 20677-2013 推荐硬胶底层+软胶面层（1~2 层，总厚 3~8 mm，如硬胶 3 + 软胶 2 mm）；单层硬/半硬胶亦允许"
                    } else {
                        "单层/双层结构（塑料/砖板常用单层）"
                    }
                }),
            );
            out.insert(
                "base_layer_thickness_mm".into(),
                json!({
                    "visible": cur_layers >= 2,
                    "default": default_base,
                    "hint": format!(
                        "当前分层：底层 {:.1} mm + 面层 {:.1} mm = 总厚 {:.1} mm（国标压延胶板常用 2mm/3mm，5mm 默认 3+2）",
                        cur_base, cur_top, cur_total
                    )
                }),
            );
            out.insert(
                "corner_fillet_r_mm".into(),
                json!({
                    "visible": true,
                    "default": if is_rubber { 10.0 } else { 5.0 },
                    "hint": "HG/T 20678-2023（推荐性标准）建议衬胶钢壳内转角圆弧半径不小于 R5 mm，推荐 R10 mm（原文条款待核）"
                }),
            );
            out.insert(
                "nozzle_fillet_r_mm".into(),
                json!({
                    "visible": true,
                    "default": if is_rubber { 6.0 } else { 4.0 },
                    "hint": "HG/T 20677-2013 建议接管根部及法兰密封面翻边转角圆弧 ≥ R5 mm，推荐 R6 mm"
                }),
            );
            out.insert(
                "cover_heads".into(),
                json!({
                    "visible": true,
                    "default": is_rubber,
                    "hint": "自动连续包覆相邻左/右封头内表面（平盖/椭圆/碟形/半球）"
                }),
            );
            out.insert(
                "cover_nozzles".into(),
                json!({
                    "visible": true,
                    "default": is_rubber,
                    "hint": "自动衬覆管口/人孔内壁并翻边至法兰密封面（避让螺栓孔）及人孔盖内衬"
                }),
            );
            if !ls.vent_hole_allowed {
                out.insert(
                    "with_vent_hole".into(),
                    json!({ "visible": false, "value": false, "hint": vent_note }),
                );
            }
        }
    }

    if let Some(di) = parent_di {
        let hint = match itype {
            "demister" => {
                format!("HG/T 21618-1998 丝网除沫器：默认外径取筒体内径 DN{di:.0}，厚 100~150 mm")
            }
            "insulation_ring" => format!("筒体外壁保温支撑圈（DN{di:.0}），填保温层厚度自动定圈宽"),
            "tray_support_ring" => format!("JB/T 1205-2023 塔板支承圈（DN{di:.0}），自动贴合筒体内壁"),
            "impingement_plate" => "防冲板：常设在气液入口正对面，外径约接管外径 1.2~1.5 倍".into(),
            "vortex_breaker" => "防涡板：十字挡板，常设于底部排液口上方".into(),
            "lining" => format!("防腐内衬层（DN{di:.0}，HG/T 4088-2024 / HG/T 20677-2013 / GB/T 25025-2025）"),
            _ => format!("自动匹配父筒节内径 DN{di:.0}，留空按标准取值"),
        };
        out.insert("internal_type".into(), json!({ "hint": hint }));
    }
    out
}

pub(crate) fn patch_stiffener(values: &Value, doc: Option<&Document>) -> Map<String, Value> {
    let mut out = Map::new();
    let q = AssemblyQuery::new(doc);
    let candidates = q.parent_choices(&["shell"]);
    let selected_parent_id =
        patch_parent_id(&mut out, values, &candidates, str_val(values, "parent_id"));
    let parent_di = selected_parent_id
        .as_deref()
        .and_then(|pid| candidates.iter().find(|c| c.id == pid))
        .map(|c| main_di_mm(c))
        .filter(|&d| d > 0.0);

    let is_tee = !str_val(values, "profile_type")
        .unwrap_or("tee")
        .eq_ignore_ascii_case("flat");
    out.insert("flange_width_mm".into(), json!({ "visible": is_tee }));
    out.insert("flange_thickness_mm".into(), json!({ "visible": is_tee }));
    if let Some(di) = parent_di {
        out.insert(
            "profile_type".into(),
            json!({
                "hint": format!(
                    "GB/T 150.3-2024 外压加强圈（DN{di:.0}）：{}",
                    if is_tee { "T 型组合截面惯性矩高，适合大直径外压筒体" } else { "扁钢圈结构紧凑，适合中小直径" }
                )
            }),
        );
    }
    out
}

pub(crate) fn patch_coil(values: &Value, doc: Option<&Document>) -> Map<String, Value> {
    let mut out = Map::new();
    let q = AssemblyQuery::new(doc);
    let candidates = q.parent_choices(&["shell"]);
    let selected_parent_id =
        patch_parent_id(&mut out, values, &candidates, str_val(values, "parent_id"));
    let parent = selected_parent_id
        .as_deref()
        .and_then(|pid| candidates.iter().find(|c| c.id == pid));
    let placement = str_val(values, "placement").unwrap_or("internal");
    if let Some(p) = parent {
        let di = main_di_mm(p);
        let t = p
            .params
            .get("nominal_thickness_mm")
            .and_then(|v| v.as_f64())
            .unwrap_or(10.0);
        if di > 0.0 {
            let rec = if placement == "external" {
                di + 2.0 * t + 120.0
            } else {
                (di - 200.0).max(200.0)
            };
            out.insert(
                "coil_diameter_mm".into(),
                json!({
                    "default": rec,
                    "hint": format!(
                        "父筒节 DN{di:.0}：{}推荐中心圆 Ø{rec:.0} mm",
                        if placement == "external" { "外盘管" } else { "内盘管" }
                    )
                }),
            );
        }
    }
    out
}

pub(super) fn patch_agitator(values: &Value, doc: Option<&Document>) -> Map<String, Value> {
    let mut out = Map::new();
    let q = AssemblyQuery::new(doc);
    let candidates = q.parent_choices(&[
        "elliptical_head",
        "dished_head",
        "spherical_head",
        "flat_head",
        "shell",
    ]);
    let selected_parent_id =
        patch_parent_id(&mut out, values, &candidates, str_val(values, "parent_id"));
    let parent = selected_parent_id
        .as_deref()
        .and_then(|pid| candidates.iter().find(|c| c.id == pid));

    let power_kw = values
        .get("motor_power_kw")
        .and_then(Value::as_f64)
        .unwrap_or(5.5);
    let speed_rpm = values
        .get("speed_rpm")
        .and_then(Value::as_f64)
        .unwrap_or(85.0);
    let motor_series = str_val(values, "motor_series").unwrap_or("YE3");
    let reducer_series = str_val(values, "reducer_series").unwrap_or("BLD");
    let frame_type = str_val(values, "frame_type").unwrap_or("DJ");
    let seal_type = str_val(values, "seal_type").unwrap_or("single_mech");
    let impeller_type = str_val(values, "impeller_type").unwrap_or("paddle");
    let di = parent.map(|c| main_di_mm(c)).filter(|&d| d > 0.0).unwrap_or(2000.0);

    let sel = crate::standards::data::agitator_data::select_agitator_drive(
        motor_series,
        power_kw,
        reducer_series,
        speed_rpm,
        frame_type,
        seal_type,
        impeller_type,
        2,
        di,
        None,
        2400.0,
        None,
        7930.0,
    );

    out.insert(
        "motor_power_kw".into(),
        json!({
            "hint": format!(
                "匹配电机 {} ({:.1}kW, {:.0}kg) + 减速机 {} ({:.0}kg)",
                sel.motor_model, sel.motor.power_kw, sel.motor_mass_kg, sel.reducer.model, sel.reducer.mass_kg
            ),
        }),
    );
    out.insert(
        "shaft_diam_mm".into(),
        json!({
            "default": sel.shaft_diam_mm,
            "hint": format!(
                "按 HG/T 20569 扭转刚度推荐 Ø{:.0} mm，配机架 {}（安装口 DN{:.0}）",
                sel.shaft_diam_mm, sel.frame_model, sel.frame.mounting_dn_mm
            ),
        }),
    );
    out.insert(
        "impeller_diam_mm".into(),
        json!({
            "default": sel.impeller_diam_mm,
            "hint": format!(
                "容器内径 DN{di:.0}，{} 推荐桨径 Ø{:.0} mm（整套预估 {:.0} kg）",
                sel.impeller.label_cn, sel.impeller_diam_mm, sel.total_mass_kg
            ),
        }),
    );
    out
}
