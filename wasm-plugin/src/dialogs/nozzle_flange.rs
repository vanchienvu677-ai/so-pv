//! 管口、人孔/手孔、容器设备法兰与补强圈动态表单联动。

use super::common::{
    bool_val, num_val, patch_axial_ref_hint, patch_parent_id, str_val, CLASS_RATINGS, PN_RATINGS,
};
use crate::catalog;
use crate::parent_resolve::resolve_axial_x;
use crate::query::{
    is_head_kind, main_di_mm, recommended_class_rating, recommended_pn_rating, AssemblyQuery,
};
use crate::schema::Document;
use crate::topology;
use serde_json::{json, Map, Value};

/// 管口/人孔实时净距预检：在用户调节 `axial_pos_mm` / `angle_deg` / `dn` 时实时反馈
/// 相邻管口净距、环焊缝边距及纵焊缝避让告警（纯内存解析，零宿主调用）。
fn nozzle_clearance_hint(
    doc: Option<&Document>,
    parent_id: &str,
    values: &Value,
    eff_od: f64,
) -> Option<String> {
    let a = doc.and_then(|d| d.assembly())?;
    let axial_pos = num_val(values, "axial_pos_mm")?;
    let axial_ref = str_val(values, "axial_ref").unwrap_or("left_tl");
    let angle_deg = num_val(values, "angle_deg").unwrap_or(0.0);
    let edit_id = str_val(values, "edit_id");

    let slots = topology::layout(&a.main_components).ok()?;
    let slot = slots.iter().find(|s| s.id == parent_id)?;
    let parent = a.main_components.iter().find(|c| c.id == parent_id)?;
    let di = main_di_mm(parent);
    let t = parent
        .params
        .get("nominal_thickness_mm")
        .or_else(|| parent.params.get("thickness_mm"))
        .and_then(|v| v.as_f64())
        .unwrap_or(10.0);
    let r_out = di * 0.5 + t;
    let x_abs = resolve_axial_x(slot, axial_ref, axial_pos, "父构件").ok()?;

    let mut warns: Vec<String> = Vec::new();

    // 1) 环焊缝净距（GB/T 150 建议 ≥ max(3δn, 100 mm)）
    let min_girth = (3.0 * t).max(100.0);
    let left_gap = (x_abs - slot.start_mm) - eff_od * 0.5;
    let right_gap = (slot.end_mm() - x_abs) - eff_od * 0.5;
    let girth_gap = left_gap.min(right_gap);
    if girth_gap < min_girth {
        warns.push(format!(
            "⚠️ 距环焊缝边缘仅 {girth_gap:.0} mm（建议 ≥ {min_girth:.0} mm）"
        ));
    }

    // 2) 相邻管口/人孔边缘净距（建议 ≥ 50 mm）
    let mut nearest: Option<(f64, String)> = None;
    for att in &a.attachments {
        if att.kind != "nozzle_manhole" || att.parent_id.as_deref() != Some(parent_id) {
            continue;
        }
        if edit_id == Some(att.id.as_str()) {
            continue;
        }
        let Some(ox) = att.params.get("abs_x_mm").and_then(|v| v.as_f64()) else {
            continue;
        };
        let oa = att
            .params
            .get("angle_deg")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let ood = att
            .params
            .get("pipe_od_mm")
            .and_then(|v| v.as_f64())
            .or_else(|| att.params.get("dn").and_then(|v| v.as_f64()).map(|d| d + 14.0))
            .unwrap_or(114.3);
        let mut da = (angle_deg - oa).abs() % 360.0;
        if da > 180.0 {
            da = 360.0 - da;
        }
        let arc = r_out * da.to_radians();
        let center_dist = (x_abs - ox).hypot(arc);
        let gap = center_dist - (eff_od + ood) * 0.5;
        if nearest.as_ref().map(|(g, _)| gap < *g).unwrap_or(true) {
            let tag = att
                .params
                .get("tag")
                .and_then(|v| v.as_str())
                .unwrap_or(&att.id)
                .to_string();
            nearest = Some((gap, tag));
        }
    }
    if let Some((gap, tag)) = nearest {
        if gap < 50.0 {
            warns.push(format!("⚠️ 距管口 {tag} 边缘净距 {gap:.0} mm（建议 ≥ 50 mm）"));
        }
    }

    // 3) 父筒节纵焊缝避让
    for w in &a.welds {
        if w.kind == "longitudinal" && w.component_id.as_deref() == Some(parent_id) {
            if let Some(wa) = w.angle_deg {
                let mut da = (angle_deg - wa).abs() % 360.0;
                if da > 180.0 {
                    da = 360.0 - da;
                }
                if r_out * da.to_radians() < eff_od * 0.5 + 25.0 {
                    warns.push(format!("⚠️ 与父筒节纵焊缝({wa:.0}°)方位过近，建议错开"));
                }
            }
        }
    }

    if warns.is_empty() {
        Some(format!(
            "✅ 净距预检通过（绝对坐标 {x_abs:.0} mm，距环焊缝 {girth_gap:.0} mm）"
        ))
    } else {
        Some(warns.join("；"))
    }
}

pub(crate) fn patch_nozzle(values: &Value, doc: Option<&Document>) -> Map<String, Value> {
    let mut out = Map::new();
    let q = AssemblyQuery::new(doc);
    let allowed = [
        "shell",
        "elliptical_head",
        "spherical_head",
        "dished_head",
        "flat_head",
        "cone",
    ];
    let candidates = q.parent_choices(&allowed);
    let selected_parent_id =
        patch_parent_id(&mut out, values, &candidates, str_val(values, "parent_id"));
    let selected_parent = selected_parent_id
        .as_deref()
        .and_then(|pid| candidates.iter().find(|c| c.id == pid));
    let parent_is_head = selected_parent
        .map(|c| is_head_kind(&c.kind))
        .unwrap_or(false);

    let dn = num_val(values, "dn").unwrap_or(100.0);
    let series = str_val(values, "pipe_series").unwrap_or("A");
    let std_od = catalog::pipe_od(dn, series);
    let eff_od = num_val(values, "pipe_od_mm")
        .or(std_od)
        .unwrap_or((dn + 14.0).max(21.3));

    let mut rad_off_patch = Map::new();
    rad_off_patch.insert("visible".into(), json!(parent_is_head));
    if parent_is_head {
        if let Some(p) = selected_parent {
            let p_di = main_di_mm(p);
            let r_max = (p_di * 0.5 - eff_od * 0.5 - 15.0).max(0.0);
            rad_off_patch.insert("max".into(), json!(r_max.floor()));
            rad_off_patch.insert(
                "hint".into(),
                json!(format!("封头偏心距上限 {r_max:.0} mm（已扣接管半径与 15 mm 边缘余量）")),
            );
        }
    }
    out.insert("radial_offset_mm".into(), Value::Object(rad_off_patch));
    let mut ax_patch = Map::new();
    ax_patch.insert("visible".into(), json!(!parent_is_head));
    if !parent_is_head {
        if let Some(ref pid) = selected_parent_id {
            if let Some(hint) = nozzle_clearance_hint(doc, pid, values, eff_od) {
                ax_patch.insert("hint".into(), json!(hint));
            }
        }
    }
    out.insert("axial_pos_mm".into(), Value::Object(ax_patch));
    patch_axial_ref_hint(&mut out, doc, !parent_is_head);
    if let Some(od) = std_od {
        out.insert(
            "pipe_od_mm".into(),
            json!({
                "hint": format!("DN{dn:.0} {series} 系列标准外径 Ø{od:.1} mm，留空自动取值")
            }),
        );
    }

    // 原位编辑时预告绑定补强圈与翻边内衬的二次级联影响
    if let (Some(edit_id), Some(a)) = (str_val(values, "edit_id"), doc.and_then(|d| d.assembly())) {
        if let Some(old_nz) = a.attachments.iter().find(|t| t.id == edit_id) {
            let old_tag = old_nz.params.get("tag").and_then(|v| v.as_str()).unwrap_or("");
            let repad_cnt = if old_tag.is_empty() {
                0
            } else {
                a.attachments
                    .iter()
                    .filter(|t| {
                        t.kind == "repad"
                            && t.params
                                .get("nozzle_tag")
                                .and_then(|v| v.as_str())
                                .map(|rt| rt.eq_ignore_ascii_case(old_tag))
                                .unwrap_or(false)
                    })
                    .count()
            };
            let lining_cnt = a
                .attachments
                .iter()
                .filter(|t| {
                    t.kind == "lining"
                        && t.params.get("cover_nozzles").and_then(|v| v.as_bool()) != Some(false)
                })
                .count();
            if repad_cnt > 0 || lining_cnt > 0 {
                out.insert(
                    "dn".into(),
                    json!({
                        "hint": format!(
                            "原位修改提交后将自动联动重算 {repad_cnt} 件绑定补强圈、{lining_cnt} 套翻边内衬"
                        )
                    }),
                );
            }
        }
    }

    out.insert("with_gusset".into(), json!({ "visible": dn <= 40.0 }));

    let with_flange = bool_val(values, "with_flange").unwrap_or(true);
    let flange_std = str_val(values, "flange_standard").unwrap_or("HG/T 20592-2009");
    let is_class_std = flange_std.contains("20615")
        || flange_std.contains("9124.2")
        || flange_std.contains("B16")
        || flange_std.contains("ASME");
    let next_n = q.next_tag("N");
    if str_val(values, "tag").is_none() {
        out.insert("tag".into(), json!({ "default": next_n, "value": next_n }));
    }

    let design_p = q.max_design_pressure_mpa();
    let rec_rating = if is_class_std {
        design_p
            .map(recommended_class_rating)
            .unwrap_or("Class 150")
    } else {
        design_p.map(recommended_pn_rating).unwrap_or("PN16")
    };
    let cur_rating = str_val(values, "pressure_rating").unwrap_or(rec_rating);

    let effective_rating: &str;
    let mut rating_patch = Map::new();
    rating_patch.insert("visible".into(), json!(with_flange));
    if is_class_std {
        rating_patch.insert("choices".into(), json!(CLASS_RATINGS));
        rating_patch.insert("default".into(), json!(rec_rating));
        if !CLASS_RATINGS.contains(&cur_rating) {
            rating_patch.insert("value".into(), json!(rec_rating));
            effective_rating = rec_rating;
        } else {
            effective_rating = cur_rating;
        }
    } else {
        rating_patch.insert("choices".into(), json!(PN_RATINGS));
        rating_patch.insert("default".into(), json!(rec_rating));
        if !PN_RATINGS.contains(&cur_rating) {
            rating_patch.insert("value".into(), json!(rec_rating));
            effective_rating = rec_rating;
        } else {
            effective_rating = cur_rating;
        }
    }
    if let Some(p) = design_p {
        rating_patch.insert(
            "hint".into(),
            json!(format!("按技术特性表设计压力 {p:.2} MPa 推荐 {rec_rating}")),
        );
    }
    out.insert("pressure_rating".into(), Value::Object(rating_patch));

    for key in [
        "flange_standard",
        "flange_type",
        "facing",
        "with_bolt_holes",
        "with_blind",
    ] {
        out.insert(key.into(), json!({ "visible": with_flange }));
    }

    let ftype_cur = str_val(values, "flange_type").unwrap_or("WN");
    let is_forged = bool_val(values, "forged_neck").unwrap_or(false)
        || matches!(
            ftype_cur.to_ascii_uppercase().as_str(),
            "FORGED_NECK" | "04-1484" | "LWN"
        );
    if is_forged {
        let forged_od = num_val(values, "pipe_od_mm")
            .or(std_od)
            .unwrap_or((dn + 14.0).max(21.3));
        let forged_wall = num_val(values, "pipe_thickness_mm").unwrap_or(6.0);
        let forged_h = num_val(values, "projection_mm").unwrap_or(220.0);
        let fg = crate::standards::data::vcad_forging_data::lookup_or_derive(dn, forged_od, forged_wall, forged_h);
        out.insert(
            "forged_neck".into(),
            json!({
                "hint": format!(
                    "ASME B16.5 LWN / HG/T 20615-2009 (锻件材料 NB/T 47008-2017) 整体补强锻件接管：大端 Ø{:.0} → 小端 Ø{:.0} · 总高 {:.0} mm（免补强圈）",
                    fg.large_end_od_mm, fg.small_end_od_mm, fg.total_height_mm
                )
            }),
        );
    }

    if with_flange {
        let od = num_val(values, "pipe_od_mm")
            .or(std_od)
            .unwrap_or((dn + 14.0).max(21.3));
        let lookup_ft = if matches!(
            ftype_cur.to_ascii_uppercase().as_str(),
            "FORGED_NECK" | "04-1484"
        ) {
            "WN"
        } else {
            ftype_cur
        };
        if let Err(combo_err) = catalog::validate_pipe_flange_combo(flange_std, lookup_ft, effective_rating, dn) {
            out.insert(
                "flange_type".into(),
                json!({ "visible": true, "hint": format!("⚠️ {combo_err}") }),
            );
        }
        let fdims = catalog::flange_dims_by_type(flange_std, lookup_ft, effective_rating, dn, od);
        out.insert(
            "with_flange".into(),
            json!({
                "hint": format!(
                    "{effective_rating} DN{dn:.0}：法兰外径 Ø{:.0} · 厚 {:.1} · 螺栓 {}×Ø{:.0}",
                    fdims.od_mm, fdims.thickness_mm, fdims.bolt_count, fdims.bolt_hole_mm
                )
            }),
        );
    }

    out
}

pub(crate) fn patch_manhole(values: &Value, doc: Option<&Document>) -> Map<String, Value> {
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
    let parent_is_head = selected_parent_id
        .as_deref()
        .and_then(|pid| candidates.iter().find(|c| c.id == pid))
        .map(|c| is_head_kind(&c.kind))
        .unwrap_or(false);

    out.insert(
        "radial_offset_mm".into(),
        json!({ "visible": parent_is_head }),
    );
    patch_axial_ref_hint(&mut out, doc, !parent_is_head);

    let std_name = str_val(values, "standard").unwrap_or("HG/T 21518-2014");
    let mspec = crate::standards::spec::manhole_spec(std_name);
    let is_handhole = mspec.is_handhole;
    let (dn_choices, rating_choices) = (mspec.dn_choices, mspec.rating_choices);
    let snapped_default_dn = mspec.default_dn;
    let raw_dn = num_val(values, "dn").unwrap_or(snapped_default_dn);
    let dn_in_choices = dn_choices.iter().any(|&c| (c - raw_dn).abs() < 1.0);
    let dn = if dn_in_choices {
        raw_dn
    } else {
        snapped_default_dn
    };
    let mut ax_patch = Map::new();
    ax_patch.insert("visible".into(), json!(!parent_is_head));
    if !parent_is_head {
        if let Some(ref pid) = selected_parent_id {
            if let Some(hint) = nozzle_clearance_hint(doc, pid, values, dn + 20.0) {
                ax_patch.insert("hint".into(), json!(hint));
            }
        }
    }
    out.insert("axial_pos_mm".into(), Value::Object(ax_patch));
    let mut dn_patch = Map::new();
    dn_patch.insert("choices".into(), json!(dn_choices));
    dn_patch.insert("default".into(), json!(snapped_default_dn));
    if !dn_in_choices {
        dn_patch.insert("value".into(), json!(dn));
    }
    if let (Some(edit_id), Some(a)) = (str_val(values, "edit_id"), doc.and_then(|d| d.assembly())) {
        if let Some(old_mh) = a.attachments.iter().find(|t| t.id == edit_id) {
            let old_tag = old_mh.params.get("tag").and_then(|v| v.as_str()).unwrap_or("");
            let repad_cnt = if old_tag.is_empty() {
                0
            } else {
                a.attachments
                    .iter()
                    .filter(|t| {
                        t.kind == "repad"
                            && t.params
                                .get("nozzle_tag")
                                .and_then(|v| v.as_str())
                                .map(|rt| rt.eq_ignore_ascii_case(old_tag))
                                .unwrap_or(false)
                    })
                    .count()
            };
            let lining_cnt = a
                .attachments
                .iter()
                .filter(|t| {
                    t.kind == "lining"
                        && t.params.get("cover_nozzles").and_then(|v| v.as_bool()) != Some(false)
                })
                .count();
            if repad_cnt > 0 || lining_cnt > 0 {
                dn_patch.insert(
                    "hint".into(),
                    json!(format!(
                        "原位修改提交后将自动联动重算 {repad_cnt} 件绑定补强圈、{lining_cnt} 套翻边内衬"
                    )),
                );
            }
        }
    }
    out.insert("dn".into(), Value::Object(dn_patch));

    let tag_prefix = if is_handhole || dn <= 260.0 { "H" } else { "M" };
    let next_m = q.next_tag(tag_prefix);
    if str_val(values, "tag").is_none() {
        out.insert("tag".into(), json!({ "default": next_m, "value": next_m }));
    }

    // 按当前标准 + 当前 DN 实时过滤真实合法的压力等级组合（如 HG/T 21518 DN600 不允许 PN63，PN63 仅覆盖 DN400）。
    let valid_ratings: Vec<&str> = rating_choices
        .iter()
        .copied()
        .filter(|r| crate::standards::spec::validate_manhole_spec(std_name, dn, r).is_ok())
        .collect();
    let eff_rating_choices: &[&str] = if valid_ratings.is_empty() {
        rating_choices
    } else {
        &valid_ratings
    };

    let design_p = q.max_design_pressure_mpa();
    let raw_rec_pn = design_p
        .map(recommended_pn_rating)
        .unwrap_or(eff_rating_choices[0]);
    let rec_pn = if eff_rating_choices.contains(&raw_rec_pn) {
        raw_rec_pn
    } else {
        eff_rating_choices[0]
    };
    let cur_rating = str_val(values, "pressure_rating");
    let rating_in_choices = cur_rating
        .map(|r| eff_rating_choices.iter().any(|c| c.eq_ignore_ascii_case(r)))
        .unwrap_or(false);
    let rating = if rating_in_choices {
        cur_rating.unwrap_or(rec_pn)
    } else {
        rec_pn
    };
    let mut rating_patch = Map::new();
    rating_patch.insert("choices".into(), json!(eff_rating_choices));
    rating_patch.insert("default".into(), json!(rec_pn));
    if !rating_in_choices {
        rating_patch.insert("value".into(), json!(rating));
    }
    if let Some(p) = design_p {
        rating_patch.insert(
            "hint".into(),
            json!(format!(
                "按设计压力 {p:.2} MPa 推荐 {rec_pn}（当前标准 DN{dn:.0} 支持 {}）",
                eff_rating_choices.join("/")
            )),
        );
    }
    out.insert("pressure_rating".into(), Value::Object(rating_patch));
    let std_u = std_name.to_ascii_uppercase();
    let show_davit = (!is_handhole && !std_u.contains("21515"))
        || std_u.contains("21532")
        || std_u.contains("21535");
    let show_bolts = !std_u.contains("21525") && !std_u.contains("21534");
    let supports_mfm_tg = crate::standards::manhole::manhole_supports_mfm_tg(std_name);
    let default_facing = crate::standards::manhole::default_manhole_facing(std_name, rating);
    let facing = if supports_mfm_tg {
        let cur = str_val(values, "facing").unwrap_or("RF");
        if matches!(cur, "RF" | "MFM" | "TG") {
            cur
        } else {
            "RF"
        }
    } else {
        default_facing
    };
    let (cover_delta, h2_delta) = if supports_mfm_tg {
        crate::standards::manhole::manhole_facing_delta_mm(facing)
    } else {
        (0.0, 0.0)
    };
    let mut facing_patch = Map::new();
    facing_patch.insert("visible".into(), json!(supports_mfm_tg));
    if !supports_mfm_tg {
        facing_patch.insert("value".into(), json!(default_facing));
    } else {
        facing_patch.insert("choices".into(), json!(["RF", "MFM", "TG"]));
        if cover_delta.abs() > 0.01 {
            facing_patch.insert(
                "hint".into(),
                json!(format!(
                    "按 HG/T 21514~21524-2014 表 2.0.3：{facing} 密封面相对 RF 盖净厚 {cover_delta:+.1} mm、H2 {h2_delta:+.1} mm"
                )),
            );
        }
    }
    out.insert("facing".into(), Value::Object(facing_patch));
    out.insert("with_davit".into(), json!({ "visible": show_davit }));
    out.insert("with_bolt_holes".into(), json!({ "visible": show_bolts }));

    let mdims = catalog::manhole_dims(std_name, dn, rating);
    let eff_cover_thk = (mdims.cover_thk_mm + cover_delta).max(10.0);
    let std_neck = catalog::manhole_std_neck(std_name, dn, rating);
    if let Some((s, _, _)) = std_neck {
        out.insert(
            "neck_thickness_mm".into(),
            json!({
                "default": s,
                "hint": format!("{std_name} DN{dn:.0} 标准筒节壁厚 s = {s:.0} mm")
            }),
        );
    }
    let rec_proj = std_neck
        .map(|(_, h1, _)| h1)
        .unwrap_or_else(|| (mdims.flange_thk_mm + eff_cover_thk + 160.0).max(250.0));
    let facing_note = if supports_mfm_tg {
        format!(" · {facing}")
    } else {
        String::new()
    };
    out.insert(
        "projection_mm".into(),
        json!({
            "default": rec_proj,
            "hint": format!(
                "标准法兰 Ø{:.0} · 法兰+盖厚 {:.1} mm{facing_note} · {} 螺栓；推荐外伸 H1 = {:.0} mm",
                mdims.flange_od_mm,
                mdims.flange_thk_mm + eff_cover_thk,
                mdims.bolt_count,
                rec_proj
            )
        }),
    );

    out
}

pub(crate) fn patch_vessel_flange(values: &Value, doc: Option<&Document>) -> Map<String, Value> {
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

    let std_name = str_val(values, "standard").unwrap_or("NB/T 47023-2012");
    let pn_choices = crate::standards::spec::vessel_flange_pn_choices(std_name);
    let raw_pn = num_val(values, "pressure_mpa").unwrap_or(1.6);
    let pn_in_choices = pn_choices.iter().any(|&p| (p - raw_pn).abs() < 1e-6);
    let pn_mpa = if pn_in_choices {
        raw_pn
    } else if pn_choices.contains(&1.6) {
        1.6
    } else {
        pn_choices[0]
    };
    let mut pn_patch = Map::new();
    pn_patch.insert("choices".into(), json!(pn_choices));
    pn_patch.insert("default".into(), json!(1.6));
    if !pn_in_choices {
        pn_patch.insert("value".into(), json!(pn_mpa));
    }
    out.insert("pressure_mpa".into(), Value::Object(pn_patch));
    let dn = num_val(values, "dn").or(parent_di).unwrap_or(1000.0);

    let mut dn_patch = Map::new();
    if let Some(di) = parent_di {
        dn_patch.insert("default".into(), json!(di));
    }
    match catalog::vessel_flange_dims(std_name, pn_mpa, dn) {
        Some(dims) => {
            dn_patch.insert(
                "hint".into(),
                json!(format!(
                    "命中 {std_name} PN{pn_mpa:.1}：外径 Ø{:.0} · 厚 {:.0} · 总高 {:.0} · {} 螺栓",
                    dims.od_mm, dims.thickness_mm, dims.total_height_mm, dims.bolt_count
                )),
            );
        }
        None => {
            dn_patch.insert(
                "hint".into(),
                json!(format!(
                    "注意：{std_name} 在 PN{pn_mpa:.1} MPa 下未覆盖 DN{dn:.0}，请调整标准或压力等级"
                )),
            );
        }
    }
    out.insert("dn".into(), Value::Object(dn_patch));
    out
}

pub(crate) fn patch_repad(values: &Value, doc: Option<&Document>) -> Map<String, Value> {
    let mut out = Map::new();
    let q = AssemblyQuery::new(doc);
    let candidates = q.parent_choices(&["shell"]);
    let selected_parent_id =
        patch_parent_id(&mut out, values, &candidates, str_val(values, "parent_id"));

    let mut nozzle_tags: Vec<String> = Vec::new();
    let mut selected_nozzle_dn: Option<f64> = None;
    let cur_tag = str_val(values, "nozzle_tag");

    for att in q.attachments_by_kinds(&["nozzle_manhole"]) {
        if let Some(ref pid) = selected_parent_id {
            if att.parent_id.as_deref() != Some(pid.as_str()) {
                continue;
            }
        }
        if let Some(tag) = att.params.get("tag").and_then(|v| v.as_str()) {
            nozzle_tags.push(tag.to_string());
            if cur_tag == Some(tag) {
                selected_nozzle_dn = att.params.get("dn").and_then(|v| v.as_f64());
            }
        }
    }

    if !nozzle_tags.is_empty() {
        let mut tag_choices = Vec::with_capacity(nozzle_tags.len() + 1);
        tag_choices.push(String::new());
        tag_choices.extend(nozzle_tags.iter().cloned());
        out.insert(
            "nozzle_tag".into(),
            json!({
                "choices": tag_choices,
                "hint": format!("当前父筒节已有管口：{}（选空项则按方位角/轴向坐标独立放置）", nozzle_tags.join(" / "))
            }),
        );
    }

    let bound_to_nozzle = cur_tag.is_some();
    for key in ["angle_deg", "axial_pos_mm", "axial_ref"] {
        out.insert(key.into(), json!({ "visible": !bound_to_nozzle }));
    }

    if let Some(dn) = selected_nozzle_dn {
        if let Some(d2) = catalog::repad_standard_od(dn) {
            out.insert(
                "repad_od_mm".into(),
                json!({
                    "hint": format!("NB/T 11025-2022 表 A.1 对应 DN{dn:.0} 标准外径 D2 = {d2:.0} mm")
                }),
            );
        }
    }

    out
}
