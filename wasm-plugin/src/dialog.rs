//! `dialog@0.1` 动态表单联动（`dialog-provider::update-fields`）。
//!
//! 职责边界（与规划 v1.6/v1.7 一致）：
//! - 仅服务声明了 `dialog_hook: true` 的复杂选型表单（管口、人孔、设备法兰、补强圈、鞍座）；
//! - 纯只读：最多调用一次 `store::load()` 读取当前设备文档，绝不修改模型或存储；
//! - 返回按字段名索引的补丁对象（`visible` / `enabled` / `choices` / `default` / `value` / `hint`）。

use crate::catalog;
use crate::craft::plugin::types::PluginError;
use crate::panel;
use crate::schema::{Document, MainComponent};
use crate::store;
use crate::tech_spec;
use serde_json::{json, Map, Value};

const PN_RATINGS: &[&str] = &[
    "PN6", "PN10", "PN16", "PN25", "PN40", "PN63", "PN100", "PN160",
];
const CLASS_RATINGS: &[&str] = &[
    "Class 150",
    "Class 300",
    "Class 600",
    "Class 900",
    "Class 1500",
    "Class 2500",
];

fn str_val<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key)
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn num_val(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(|x| x.as_f64())
}

fn bool_val(v: &Value, key: &str) -> Option<bool> {
    v.get(key).and_then(|x| x.as_bool())
}

fn is_head_kind(kind: &str) -> bool {
    matches!(
        kind,
        "elliptical_head" | "spherical_head" | "dished_head" | "flat_head"
    )
}

fn max_design_pressure_mpa(doc: Option<&Document>) -> Option<f64> {
    doc?.tech_spec
        .chambers
        .iter()
        .filter_map(|c| c.design_pressure_mpa)
        .filter(|p| p.is_finite() && *p > 0.0)
        .reduce(f64::max)
}

fn recommended_pn_rating(p_mpa: f64) -> &'static str {
    if p_mpa <= 0.6 {
        "PN6"
    } else if p_mpa <= 1.0 {
        "PN10"
    } else if p_mpa <= 1.6 {
        "PN16"
    } else if p_mpa <= 2.5 {
        "PN25"
    } else if p_mpa <= 4.0 {
        "PN40"
    } else if p_mpa <= 6.3 {
        "PN63"
    } else if p_mpa <= 10.0 {
        "PN100"
    } else {
        "PN160"
    }
}

fn recommended_class_rating(p_mpa: f64) -> &'static str {
    if p_mpa <= 1.6 {
        "Class 150"
    } else if p_mpa <= 4.0 {
        "Class 300"
    } else if p_mpa <= 10.0 {
        "Class 600"
    } else if p_mpa <= 15.0 {
        "Class 900"
    } else {
        "Class 1500"
    }
}

fn next_tag(doc: Option<&Document>, prefix: &str) -> String {
    let mut max_n: u32 = 0;
    if let Some(a) = doc.and_then(|d| d.assembly()) {
        for att in &a.attachments {
            if let Some(tag) = att.params.get("tag").and_then(|v| v.as_str()) {
                if let Some(rest) = tag.strip_prefix(prefix) {
                    if let Ok(n) = rest.parse::<u32>() {
                        max_n = max_n.max(n);
                    }
                }
            }
        }
    }
    format!("{prefix}{}", max_n + 1)
}

fn main_di_mm(c: &MainComponent) -> f64 {
    let d = c
        .params
        .get("diameter_mm")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let t = c
        .params
        .get("nominal_thickness_mm")
        .or_else(|| c.params.get("thickness_mm"))
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let basis = c
        .params
        .get("diameter_basis")
        .and_then(|v| v.as_str())
        .unwrap_or("ID");
    if basis.eq_ignore_ascii_case("OD") {
        (d - 2.0 * t).max(0.0)
    } else {
        d.max(0.0)
    }
}

fn collect_parent_choices<'a>(
    doc: Option<&'a Document>,
    allowed_kinds: &[&str],
) -> Vec<&'a MainComponent> {
    let Some(a) = doc.and_then(|d| d.assembly()) else {
        return Vec::new();
    };
    a.main_components
        .iter()
        .filter(|c| allowed_kinds.contains(&c.kind.as_str()))
        .collect()
}

/// 从 `x-solidcraft-selection` 的 `target_body` 视口拾取结果中反查匹配的父构件 ID。
fn picked_parent_id(values: &Value, candidates: &[&MainComponent]) -> Option<String> {
    let arr = values.get("target_body")?.as_array()?;
    let first = arr.first()?;
    let picked = first
        .as_str()
        .or_else(|| first.get("body").and_then(|v| v.as_str()))
        .or_else(|| first.get("name").and_then(|v| v.as_str()))
        .or_else(|| first.get("component").and_then(|v| v.as_str()))
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    candidates
        .iter()
        .find(|c| {
            c.id == picked
                || c.component == picked
                || c.params.get("body").and_then(|v| v.as_str()) == Some(picked)
        })
        .map(|c| c.id.clone())
}

fn patch_parent_id(
    out: &mut Map<String, Value>,
    values: &Value,
    candidates: &[&MainComponent],
    current_parent: Option<&str>,
) -> Option<String> {
    if candidates.is_empty() {
        return current_parent.map(str::to_string);
    }
    let ids: Vec<String> = candidates.iter().map(|c| c.id.clone()).collect();
    let default_id = candidates
        .iter()
        .find(|c| c.kind == "shell")
        .or_else(|| candidates.first())
        .map(|c| c.id.clone())
        .unwrap_or_default();

    let picked = picked_parent_id(values, candidates);
    let mut patch = Map::new();
    patch.insert("choices".into(), json!(ids));
    patch.insert("default".into(), json!(default_id));
    if let Some(ref pid) = picked {
        patch.insert("value".into(), json!(pid));
        patch.insert(
            "hint".into(),
            json!(format!("已按 3D 视口拾取自动锁定父构件 {pid}")),
        );
    } else if current_parent.is_none() {
        patch.insert("value".into(), json!(default_id));
    }
    out.insert("parent_id".into(), Value::Object(patch));

    picked
        .or_else(|| current_parent.map(str::to_string))
        .or(if default_id.is_empty() {
            None
        } else {
            Some(default_id)
        })
}

fn patch_nozzle(values: &Value, doc: Option<&Document>) -> Map<String, Value> {
    let mut out = Map::new();
    let allowed = [
        "shell",
        "elliptical_head",
        "spherical_head",
        "dished_head",
        "flat_head",
        "cone",
    ];
    let candidates = collect_parent_choices(doc, &allowed);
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
    out.insert("axial_pos_mm".into(), json!({ "visible": !parent_is_head }));
    out.insert("axial_ref".into(), json!({ "visible": !parent_is_head }));

    let dn = num_val(values, "dn").unwrap_or(100.0);
    let series = str_val(values, "pipe_series").unwrap_or("A");
    let std_od = catalog::pipe_od(dn, series);
    if let Some(od) = std_od {
        out.insert(
            "pipe_od_mm".into(),
            json!({
                "hint": format!("DN{dn:.0} {series} 系列标准外径 Ø{od:.1} mm，留空自动取值")
            }),
        );
    }

    out.insert("with_gusset".into(), json!({ "visible": dn <= 40.0 }));

    let with_flange = bool_val(values, "with_flange").unwrap_or(true);
    let flange_std = str_val(values, "flange_standard").unwrap_or("HG/T 20592-2009");
    let is_class_std = flange_std.contains("20615")
        || flange_std.contains("9124.2")
        || flange_std.contains("B16")
        || flange_std.contains("ASME");
    let next_n = next_tag(doc, "N");
    if str_val(values, "tag").is_none() {
        out.insert("tag".into(), json!({ "default": next_n, "value": next_n }));
    }

    let design_p = max_design_pressure_mpa(doc);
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
        let fg = crate::vcad_forging_data::lookup_or_derive(dn, forged_od, forged_wall, forged_h);
        out.insert(
            "forged_neck".into(),
            json!({
                "hint": format!(
                    "NB/T 47008-2017 (04-1484) 整体补强锻件接管：大端 Ø{:.0} → 小端 Ø{:.0} · 总高 {:.0} mm（免补强圈）",
                    fg.large_end_od_mm, fg.small_end_od_mm, fg.total_height_mm
                )
            }),
        );
    }

    if with_flange {
        let od = num_val(values, "pipe_od_mm")
            .or(std_od)
            .unwrap_or((dn + 14.0).max(21.3));
        let fdims = catalog::flange_dims_by_type(flange_std, ftype_cur, effective_rating, dn, od);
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

fn patch_manhole(values: &Value, doc: Option<&Document>) -> Map<String, Value> {
    let mut out = Map::new();
    let allowed = [
        "shell",
        "elliptical_head",
        "spherical_head",
        "dished_head",
        "flat_head",
    ];
    let candidates = collect_parent_choices(doc, &allowed);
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
    out.insert("axial_pos_mm".into(), json!({ "visible": !parent_is_head }));
    out.insert("axial_ref".into(), json!({ "visible": !parent_is_head }));

    let std_name = str_val(values, "standard").unwrap_or("HG/T 21518-2014");
    let dn = num_val(values, "dn").unwrap_or(500.0);
    let tag_prefix = if dn <= 250.0 { "H" } else { "M" };
    let next_m = next_tag(doc, tag_prefix);
    if str_val(values, "tag").is_none() {
        out.insert("tag".into(), json!({ "default": next_m, "value": next_m }));
    }
    let rec_pn = max_design_pressure_mpa(doc)
        .map(recommended_pn_rating)
        .unwrap_or("PN16");
    let rating = str_val(values, "pressure_rating").unwrap_or(rec_pn);
    if let Some(p) = max_design_pressure_mpa(doc) {
        out.insert(
            "pressure_rating".into(),
            json!({ "default": rec_pn, "hint": format!("按设计压力 {p:.2} MPa 推荐 {rec_pn}") }),
        );
    }
    let mdims = catalog::manhole_dims(std_name, dn, rating);
    let rec_proj = (mdims.flange_thk_mm + mdims.cover_thk_mm + 160.0).max(250.0);
    out.insert(
        "projection_mm".into(),
        json!({
            "default": rec_proj,
            "hint": format!(
                "标准法兰 Ø{:.0} · 法兰+盖厚 {:.0} mm · {} 螺栓；推荐外伸 ≥ {:.0} mm",
                mdims.flange_od_mm,
                mdims.flange_thk_mm + mdims.cover_thk_mm,
                mdims.bolt_count,
                rec_proj
            )
        }),
    );

    out
}

fn patch_vessel_flange(values: &Value, doc: Option<&Document>) -> Map<String, Value> {
    let mut out = Map::new();
    let candidates = collect_parent_choices(doc, &["shell"]);
    let selected_parent_id =
        patch_parent_id(&mut out, values, &candidates, str_val(values, "parent_id"));
    let parent_di = selected_parent_id
        .as_deref()
        .and_then(|pid| candidates.iter().find(|c| c.id == pid))
        .map(|c| main_di_mm(c))
        .filter(|&d| d > 0.0);

    let std_name = str_val(values, "standard").unwrap_or("NB/T 47023-2012");
    let pn_mpa = num_val(values, "pressure_mpa").unwrap_or(1.6);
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

fn patch_repad(values: &Value, doc: Option<&Document>) -> Map<String, Value> {
    let mut out = Map::new();
    let candidates = collect_parent_choices(doc, &["shell"]);
    let selected_parent_id =
        patch_parent_id(&mut out, values, &candidates, str_val(values, "parent_id"));

    let mut nozzle_tags: Vec<String> = Vec::new();
    let mut selected_nozzle_dn: Option<f64> = None;
    let cur_tag = str_val(values, "nozzle_tag");

    if let Some(a) = doc.and_then(|d| d.assembly()) {
        for att in &a.attachments {
            if att.kind != "nozzle_manhole" {
                continue;
            }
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
    }

    if !nozzle_tags.is_empty() {
        out.insert("nozzle_tag".into(), json!({ "choices": nozzle_tags }));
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

fn patch_support(values: &Value, doc: Option<&Document>) -> Map<String, Value> {
    let mut out = Map::new();
    let candidates = collect_parent_choices(doc, &["shell"]);
    let selected_parent_id =
        patch_parent_id(&mut out, values, &candidates, str_val(values, "parent_id"));

    let pair_mode = bool_val(values, "pair_symmetric").unwrap_or(false);
    out.insert("end_kind".into(), json!({ "visible": !pair_mode }));
    out.insert("ref_end".into(), json!({ "visible": !pair_mode }));
    if doc
        .and_then(|d| d.assembly())
        .map(|a| a.orientation.eq_ignore_ascii_case("vertical"))
        .unwrap_or(false)
    {
        out.insert(
            "saddle_type".into(),
            json!({ "hint": "提示：当前设备为立式装配，立式设备通常使用裙座/耳座/支腿" }),
        );
    }

    let total_shell_len: f64 = candidates
        .iter()
        .filter_map(|c| c.params.get("length_mm").and_then(|v| v.as_f64()))
        .sum();

    if let Some(parent) = selected_parent_id
        .as_deref()
        .and_then(|pid| candidates.iter().find(|c| c.id == pid))
    {
        let di = main_di_mm(parent);
        if di > 0.0 {
            let ri = di * 0.5;
            let a_max = if total_shell_len > 0.0 {
                (0.2 * total_shell_len).min(0.5 * ri)
            } else {
                0.5 * ri
            };
            let stype = str_val(values, "saddle_type").unwrap_or("BI");
            let sdims = catalog::saddle_standard_dims(di, stype);
            out.insert(
                "a_mm".into(),
                json!({
                    "hint": format!(
                        "NB/T 47065.1-2018 推荐 A ≤ {:.0} mm；{stype} 型查表 H={:.0} · 宽 {:.0} · 底板 {:.0}×{:.0}",
                        a_max,
                        sdims.center_height_mm,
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

fn prefill_str(out: &mut Map<String, Value>, values: &Value, key: &str, saved: &str) {
    if saved.trim().is_empty() {
        return;
    }
    let mut patch = Map::new();
    patch.insert("default".into(), json!(saved));
    if str_val(values, key).is_none() {
        patch.insert("value".into(), json!(saved));
    }
    out.insert(key.into(), Value::Object(patch));
}

fn prefill_f64(out: &mut Map<String, Value>, values: &Value, key: &str, saved: Option<f64>) {
    let Some(v) = saved else {
        return;
    };
    let mut patch = Map::new();
    patch.insert("default".into(), json!(v));
    if num_val(values, key).is_none() {
        patch.insert("value".into(), json!(v));
    }
    out.insert(key.into(), Value::Object(patch));
}

fn prefill_bool(out: &mut Map<String, Value>, values: &Value, key: &str, saved: Option<bool>) {
    let Some(b) = saved else {
        return;
    };
    let mut patch = Map::new();
    patch.insert("default".into(), json!(b));
    if bool_val(values, key).is_none() {
        patch.insert("value".into(), json!(b));
    }
    out.insert(key.into(), Value::Object(patch));
}

fn patch_tech_spec(values: &Value, doc: Option<&Document>) -> Map<String, Value> {
    let mut out = Map::new();
    let ts = doc.map(|d| &d.tech_spec);
    let vessel_vol = doc.map(panel::vessel_volume_m3).unwrap_or(0.0);

    // 1) 整机级字段打开即回填（新设计时从 user-storage@0.1 回填用户常用设计规范）
    if let Some(ts) = ts {
        prefill_str(&mut out, values, "vessel_tag", &ts.vessel_tag);
        prefill_str(&mut out, values, "vessel_name", &ts.vessel_name);
        prefill_str(&mut out, values, "design_code", &ts.design_code);
        if let Some(life) = ts.design_life_years {
            let mut patch = Map::new();
            patch.insert("default".into(), json!(life));
            if values
                .get("design_life_years")
                .and_then(|v| v.as_u64())
                .is_none()
            {
                patch.insert("value".into(), json!(life));
            }
            out.insert("design_life_years".into(), Value::Object(patch));
        }
        prefill_f64(
            &mut out,
            values,
            "insulation_thickness_mm",
            ts.insulation_thickness_mm,
        );
        if let Some(ref dwg) = ts.drawing_no {
            prefill_str(&mut out, values, "drawing_no", dwg);
        }
        if let Some(ref rev) = ts.revision {
            prefill_str(&mut out, values, "revision", rev);
        }
    } else if let Some(pref_code) = store::pref_get_str("default_design_code") {
        prefill_str(&mut out, values, "design_code", &pref_code);
    }

    // 2) 多腔下拉切换（表单不暴露数组）
    let mut chamber_choices: Vec<String> = ts
        .map(|t| t.chambers.iter().map(|c| c.id.clone()).collect())
        .unwrap_or_default();
    if chamber_choices.is_empty() {
        chamber_choices.push("ch_1".to_string());
    }
    chamber_choices.push("new".to_string());
    let default_cid = chamber_choices[0].clone();
    let cur_cid = str_val(values, "chamber_id")
        .map(str::to_string)
        .unwrap_or_else(|| default_cid.clone());
    let mut cid_patch = Map::new();
    cid_patch.insert("choices".into(), json!(chamber_choices));
    cid_patch.insert("default".into(), json!(default_cid));
    if str_val(values, "chamber_id").is_none() {
        cid_patch.insert("value".into(), json!(default_cid));
    }
    out.insert("chamber_id".into(), Value::Object(cid_patch));

    // 3) 选中腔体的参数回填与删腔折叠
    let action = str_val(values, "chamber_action").unwrap_or("upsert");
    let is_delete = action.eq_ignore_ascii_case("delete");
    let chamber_fields = [
        "chamber_name",
        "design_pressure_mpa",
        "work_pressure_mpa",
        "design_temp_c",
        "medium",
        "medium_group",
        "toxicity_hazard",
        "chamber_volume_m3",
        "corrosion_allowance_mm",
        "weld_efficiency",
        "ndt_method",
        "ndt_ratio_pct",
        "ndt_grade",
        "pwht",
        "test_medium",
        "test_position",
        "test_pressure_mpa",
    ];

    let saved_ch = ts.and_then(|t| t.chambers.iter().find(|c| c.id == cur_cid));
    if !is_delete {
        if let Some(ch) = saved_ch {
            prefill_str(&mut out, values, "chamber_name", &ch.name);
            prefill_f64(
                &mut out,
                values,
                "design_pressure_mpa",
                ch.design_pressure_mpa,
            );
            prefill_f64(&mut out, values, "work_pressure_mpa", ch.work_pressure_mpa);
            prefill_f64(&mut out, values, "design_temp_c", ch.design_temp_c);
            if let Some(ref m) = ch.medium {
                prefill_str(&mut out, values, "medium", m);
            }
            if let Some(ref mg) = ch.medium_group {
                prefill_str(&mut out, values, "medium_group", mg);
            }
            if let Some(ref tox) = ch.toxicity_hazard {
                prefill_str(&mut out, values, "toxicity_hazard", tox);
            }
            prefill_f64(
                &mut out,
                values,
                "chamber_volume_m3",
                ch.extra.get("volume_m3").and_then(|v| v.as_f64()),
            );
            prefill_f64(
                &mut out,
                values,
                "corrosion_allowance_mm",
                ch.corrosion_allowance_mm,
            );
            prefill_f64(&mut out, values, "weld_efficiency", ch.weld_efficiency);
            if let Some(ref ndt) = ch.ndt_method {
                prefill_str(&mut out, values, "ndt_method", ndt);
            }
            prefill_f64(&mut out, values, "ndt_ratio_pct", ch.ndt_ratio_pct);
            if let Some(ref g) = ch.ndt_grade {
                prefill_str(&mut out, values, "ndt_grade", g);
            }
            prefill_bool(&mut out, values, "pwht", ch.pwht);
            if let Some(ref tm) = ch.test_medium {
                prefill_str(&mut out, values, "test_medium", tm);
            }
            if let Some(ref tp) = ch.test_position {
                prefill_str(&mut out, values, "test_position", tp);
            }
            prefill_f64(&mut out, values, "test_pressure_mpa", ch.test_pressure_mpa);
        }
    }
    for key in chamber_fields {
        let entry = out
            .entry(key.to_string())
            .or_insert_with(|| Value::Object(Map::new()));
        if let Some(obj) = entry.as_object_mut() {
            obj.insert("visible".into(), json!(!is_delete));
        }
    }

    // 4) 实时 TSG 21-2016 分类提示与人工覆写可见性
    let eff_p = num_val(values, "design_pressure_mpa")
        .or_else(|| saved_ch.and_then(|c| c.design_pressure_mpa));
    let eff_v = num_val(values, "chamber_volume_m3")
        .filter(|&v| v > 0.0)
        .or_else(|| {
            saved_ch
                .and_then(|c| c.extra.get("volume_m3").and_then(|x| x.as_f64()))
                .filter(|&v| v > 0.0)
        })
        .unwrap_or(vessel_vol);
    let eff_mg = str_val(values, "medium_group")
        .or_else(|| saved_ch.and_then(|c| c.medium_group.as_deref()))
        .unwrap_or("second");

    let mode = str_val(values, "vessel_category_mode").unwrap_or_else(|| {
        if ts
            .map(|t| t.vessel_category_source == "override")
            .unwrap_or(false)
        {
            "override"
        } else {
            "auto"
        }
    });
    let is_override = mode.eq_ignore_ascii_case("override");

    let mut mode_patch = Map::new();
    if str_val(values, "vessel_category_mode").is_none() {
        mode_patch.insert("value".into(), json!(mode));
    }
    let hint = match eff_p {
        Some(p) if eff_v > 0.0 => {
            let res = tech_spec::classify_tsg21(eff_mg, p, eff_v);
            format!("TSG 21-2016 实时推导：{}", res.note)
        }
        _ => format!(
            "当前几何内容积 {eff_v:.3} m³；填写设计压力后按 TSG 21-2016 图 A-1/A-2 自动划类"
        ),
    };
    mode_patch.insert("hint".into(), json!(hint));
    out.insert("vessel_category_mode".into(), Value::Object(mode_patch));

    let mut ov_cat_patch = Map::new();
    ov_cat_patch.insert("visible".into(), json!(is_override));
    if is_override {
        if let Some(ts) = ts {
            if !ts.vessel_category.is_empty()
                && str_val(values, "vessel_category_override").is_none()
            {
                ov_cat_patch.insert("value".into(), json!(ts.vessel_category));
            }
        }
    }
    out.insert(
        "vessel_category_override".into(),
        Value::Object(ov_cat_patch),
    );

    let mut ov_reason_patch = Map::new();
    ov_reason_patch.insert("visible".into(), json!(is_override));
    if is_override {
        if let Some(reason) = ts.and_then(|t| t.vessel_category_override_reason.as_deref()) {
            if str_val(values, "vessel_category_override_reason").is_none() {
                ov_reason_patch.insert("value".into(), json!(reason));
            }
        }
    }
    out.insert(
        "vessel_category_override_reason".into(),
        Value::Object(ov_reason_patch),
    );

    if vessel_vol > 0.0 {
        let entry = out
            .entry("chamber_volume_m3".to_string())
            .or_insert_with(|| Value::Object(Map::new()));
        if let Some(obj) = entry.as_object_mut() {
            obj.insert(
                "hint".into(),
                json!(format!("留空自动取模型几何内容积 {vessel_vol:.3} m³")),
            );
        }
    }

    out
}

fn patch_tube_bundle(values: &Value, doc: Option<&Document>) -> Map<String, Value> {
    let mut out = Map::new();
    let candidates = collect_parent_choices(doc, &["shell"]);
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
    if let Some(rec) = crate::hx_data::find_gb151_tube_pitch(tube_od) {
        out.insert(
            "tube_pitch_mm".into(),
            json!({
                "default": rec.min_pitch_mm,
                "hint": format!(
                    "GB/T 151-2014 Φ{:.0} 最小中心距 {:.0} mm · U 形管最小弯曲半径 {:.0} mm",
                    rec.tube_od_mm, rec.min_pitch_mm, rec.u_bend_min_radius_mm
                )
            }),
        );
    }

    if let Some(di) = shell_di {
        let span = match (num_val(values, "baffle_count"), shell_len) {
            (Some(n), Some(l)) if n >= 1.0 => l / (n + 1.0),
            _ => (di * 0.5).clamp(200.0, 1200.0),
        };
        if let Some(bt) = crate::hx_data::gb151_baffle_min_thickness_mm(di, span) {
            out.insert(
                "baffle_thickness_mm".into(),
                json!({
                    "default": bt,
                    "hint": format!(
                        "GB/T 151-2014 壳径 DN{di:.0} · 跨距 {span:.0} mm → 最小折流板厚 {bt:.0} mm"
                    )
                }),
            );
        }
        if let Some(tr) = crate::hx_data::find_gb151_tie_rod(tube_od, di) {
            out.insert(
                "tube_od_mm".into(),
                json!({
                    "hint": format!(
                        "GB/T 151-2014 推荐拉杆 Ø{:.0} × 不少于 {} 根（壳径 DN{di:.0}）",
                        tr.tie_rod_dia_mm, tr.min_count
                    )
                }),
            );
        }
    }
    out
}

fn patch_vertical_support(values: &Value, doc: Option<&Document>) -> Map<String, Value> {
    let mut out = Map::new();
    let candidates = collect_parent_choices(doc, &["shell"]);
    let selected_parent_id =
        patch_parent_id(&mut out, values, &candidates, str_val(values, "parent_id"));
    let shell_di = selected_parent_id
        .as_deref()
        .and_then(|pid| candidates.iter().find(|c| c.id == pid))
        .map(|c| main_di_mm(c))
        .filter(|&d| d > 0.0);

    let stype = str_val(values, "support_type").unwrap_or("ear_lug");
    if let Some(di) = shell_di {
        if stype == "rigid_ring" {
            let series = str_val(values, "ring_series").unwrap_or("A");
            let dims = crate::parts_ext_data::ring_support_dims(series, di);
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
                    if let Some(ch) = crate::process_rules_data::find_skirt_chair_dim(bspec) {
                        format!("NB/T 47041-2014 裙座（DN{di:.0}）：推荐地脚螺栓 {} · 座高 {:.0} · 底环厚 {:.0} · 筋板厚 {:.0} mm", ch.bolt_spec, ch.height_a_mm, ch.base_ring_ref_thk_mm, ch.rib_thickness_mm)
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

fn patch_accessory(values: &Value, doc: Option<&Document>) -> Map<String, Value> {
    let mut out = Map::new();
    let allowed = [
        "shell",
        "elliptical_head",
        "spherical_head",
        "dished_head",
        "flat_head",
    ];
    let candidates = collect_parent_choices(doc, &allowed);
    let selected_parent_id =
        patch_parent_id(&mut out, values, &candidates, str_val(values, "parent_id"));
    let parent = selected_parent_id
        .as_deref()
        .and_then(|pid| candidates.iter().find(|c| c.id == pid));
    let parent_di = parent.map(|c| main_di_mm(c)).filter(|&d| d > 0.0);

    let atype = str_val(values, "accessory_type").unwrap_or("lifting_lug");
    let uses_dn = matches!(
        atype,
        "sight_glass" | "level_gauge" | "safety_valve" | "breather_valve" | "flame_arrestor"
    );
    let uses_standoff = matches!(atype, "nameplate" | "platform" | "ladder");
    out.insert("dn".into(), json!({ "visible": uses_dn }));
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
                "ladder" => "GB 4053.1-2009 梯子踏棍中心距筒壁 ≥ 150 mm，推荐 200 mm",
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
                    "hint": format!("GB 4053.3-2009 估算平台面积 ≈ {area:.2} m² · 配 H=1050 护栏、踢脚板与下部牛腿")
                }),
            );
        }
        "ladder" => {
            let len = num_val(values, "ladder_length_mm").unwrap_or(3600.0);
            let rungs = (len / 300.0).floor().max(2.0) as usize;
            let cage_note = if len > 3000.0 {
                "梯高 > 3 m，GB 4053.1-2009 强制要求配 Ø700 安全护笼"
            } else {
                "梯高 ≤ 3 m，可不设护笼"
            };
            out.insert(
                "ladder_length_mm".into(),
                json!({ "hint": format!("梯宽 450 mm · 踏棍 {rungs} 根（步距 300 mm）· {cage_note}") }),
            );
        }
        "safety_valve" => {
            let dn = num_val(values, "dn").unwrap_or(50.0).round() as u32;
            let pn = values.get("pn_bar").and_then(|v| v.as_u64()).unwrap_or(16) as u32;
            if let Some(sv) = crate::fittings_safety_data::find_safety_valve(dn, pn) {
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
        _ => {}
    }
    out
}

fn patch_internal(values: &Value, doc: Option<&Document>) -> Map<String, Value> {
    let mut out = Map::new();
    let candidates = collect_parent_choices(doc, &["shell"]);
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
    out.insert("with_vent_hole".into(), json!({ "visible": is_lining }));
    out.insert("angle_deg".into(), json!({ "visible": needs_angle }));
    out.insert("diameter_mm".into(), json!({ "visible": !is_ring && !is_lining }));
    out.insert("height_mm".into(), json!({ "visible": !is_ring && !is_lining }));
    out.insert("thickness_mm".into(), json!({ "visible": true }));

    if is_lining {
        let lcode = str_val(values, "lining_material").unwrap_or("PTFE_LINED");
        if let Some(ls) = crate::materials_data::lookup_lining(lcode) {
            let vent_note = if ls.vent_hole_allowed {
                "允许开 Φ6 壳体通气检漏孔"
            } else {
                "红线：严禁开设 Φ6 壳体通气孔"
            };
            out.insert(
                "lining_material".into(),
                json!({
                    "hint": format!(
                        "{}（{}）：默认 δ={:.1} mm · 最高 {:.0}℃ · {}",
                        ls.name_cn, ls.standard, ls.default_thickness_mm, ls.max_temp_c, vent_note
                    )
                }),
            );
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
            "lining" => format!("防腐内衬层（DN{di:.0}，HG/T 20538-2016 / HG/T 20677-2013 / GB/T 25025-2018）"),
            _ => format!("自动匹配父筒节内径 DN{di:.0}，留空按标准取值"),
        };
        out.insert("internal_type".into(), json!({ "hint": hint }));
    }
    out
}

fn patch_stiffener(values: &Value, doc: Option<&Document>) -> Map<String, Value> {
    let mut out = Map::new();
    let candidates = collect_parent_choices(doc, &["shell"]);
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

fn patch_coil(values: &Value, doc: Option<&Document>) -> Map<String, Value> {
    let mut out = Map::new();
    let candidates = collect_parent_choices(doc, &["shell"]);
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

fn patch_head_common(values: &Value, doc: Option<&Document>, is_flat: bool) -> Map<String, Value> {
    let mut out = Map::new();
    let Some(a) = doc.and_then(|d| d.assembly()) else {
        return out;
    };
    let last_shell = a
        .main_components
        .iter()
        .rev()
        .find(|c| c.kind == "shell")
        .or_else(|| a.main_components.last());
    let has_left_head = a.main_components.iter().any(|c| {
        is_head_kind(&c.kind)
            && c.params
                .get("direction")
                .and_then(|v| v.as_str())
                .map(|s| s.eq_ignore_ascii_case("-X"))
                .unwrap_or(false)
    });
    let has_right_head = a.main_components.iter().any(|c| {
        is_head_kind(&c.kind)
            && c.params
                .get("direction")
                .and_then(|v| v.as_str())
                .map(|s| !s.eq_ignore_ascii_case("-X"))
                .unwrap_or(true)
    });
    let rec_dir = if !has_left_head {
        "-X"
    } else if !has_right_head {
        "+X"
    } else {
        "+X"
    };

    if let Some(sh) = last_shell {
        let basis = sh
            .params
            .get("diameter_basis")
            .and_then(|v| v.as_str())
            .unwrap_or("ID");
        let dia = sh.params.get("diameter_mm").and_then(|v| v.as_f64());
        let thk = sh
            .params
            .get("nominal_thickness_mm")
            .or_else(|| sh.params.get("thickness_mm"))
            .and_then(|v| v.as_f64());
        let mat = sh
            .params
            .get("material")
            .and_then(|v| v.as_str())
            .unwrap_or("Q345R");
        prefill_str(&mut out, values, "diameter_basis", basis);
        prefill_f64(&mut out, values, "diameter_mm", dia);
        prefill_f64(
            &mut out,
            values,
            if is_flat {
                "thickness_mm"
            } else {
                "nominal_thickness_mm"
            },
            thk,
        );
        prefill_str(&mut out, values, "material", mat);
        let dir_note = if !has_left_head {
            "左端尚未封口，已默认 -X"
        } else if !has_right_head {
            "右端尚未封口，已默认 +X"
        } else {
            "两端已封口"
        };
        let mut dp = Map::new();
        dp.insert("default".into(), json!(rec_dir));
        if str_val(values, "direction").is_none() {
            dp.insert("value".into(), json!(rec_dir));
        }
        dp.insert(
            "hint".into(),
            json!(format!(
                "自动继承 {} DN{:.0}×δ{:.0}（{mat}）· {dir_note}",
                sh.id,
                dia.unwrap_or(0.0),
                thk.unwrap_or(0.0)
            )),
        );
        out.insert("direction".into(), Value::Object(dp));
    }
    if is_flat {
        let fh_type = str_val(values, "flat_head_type").unwrap_or("welded");
        let is_bolted = fh_type.eq_ignore_ascii_case("bolted_blind");
        let is_flanged = fh_type.eq_ignore_ascii_case("flanged");
        out.insert(
            "flat_head_type".into(),
            json!({
                "hint": "GB/T 150.3-2024 特征系数：welded 焊接(K=0.40) / flanged 翻边(K=0.33) / bolted_blind 螺栓盲板(K=0.30)"
            }),
        );
        out.insert(
            "shell_thickness_mm".into(),
            json!({ "visible": is_flanged }),
        );
        for key in [
            "facing",
            "flange_od_mm",
            "bolt_circle_mm",
            "bolt_hole_mm",
            "bolt_count",
        ] {
            out.insert(key.into(), json!({ "visible": is_bolted }));
        }
    }
    out
}

fn patch_cone(values: &Value, doc: Option<&Document>) -> Map<String, Value> {
    let mut out = Map::new();
    let Some(sh) = doc
        .and_then(|d| d.assembly())
        .and_then(|a| a.main_components.iter().rev().find(|c| c.kind == "shell"))
    else {
        return out;
    };
    let basis = sh
        .params
        .get("diameter_basis")
        .and_then(|v| v.as_str())
        .unwrap_or("ID");
    let dia = sh.params.get("diameter_mm").and_then(|v| v.as_f64());
    let thk = sh
        .params
        .get("nominal_thickness_mm")
        .and_then(|v| v.as_f64());
    let mat = sh
        .params
        .get("material")
        .and_then(|v| v.as_str())
        .unwrap_or("Q345R");
    prefill_str(&mut out, values, "diameter_basis", basis);
    prefill_f64(&mut out, values, "large_diameter_mm", dia);
    prefill_f64(&mut out, values, "nominal_thickness_mm", thk);
    prefill_str(&mut out, values, "material", mat);
    if let Some(d) = dia {
        out.insert("large_diameter_mm".into(), json!({ "default": d, "value": d, "hint": format!("自动继承 {} 大端直径 DN{d:.0}", sh.id) }));
    }
    out.insert(
        "knuckle_radius_large_mm".into(),
        json!({ "hint": "GB/T 25198-2023 折边锥壳大端过渡圆弧半径（半顶角 > 30° 推荐设置，0 为无折边）" }),
    );
    out.insert(
        "knuckle_radius_small_mm".into(),
        json!({ "hint": "GB/T 25198-2023 折边锥壳小端过渡圆弧半径（0 为无折边）" }),
    );
    out
}

const ALL_MATERIALS: &[&str] = &[
    "Q345R",
    "Q245R",
    "Q235B",
    "20",
    "Q355D",
    "16MnDR",
    "09MnNiDR",
    "15CrMoR",
    "14Cr1MoR",
    "12Cr2Mo1R",
    "12Cr1MoVR",
    "08Ni3DR",
    "06Ni9DR",
    "S30408",
    "S30403",
    "S31603",
    "S31608",
    "S32168",
    "S31008",
    "S22053",
    "S25073",
    "N08810",
    "N06625",
    "N10276",
    "TA2",
    "TA10",
    "RUBBER_LINED",
    "PTFE_LINED",
];

/// 纯函数分发器（便于无宿主单元测试）。
pub fn patch_fields(entry: &str, values: &Value, doc: Option<&Document>) -> Value {
    let mut map = match entry {
        "insert-head" | "insert-dished-head" | "insert-spherical-head" => {
            patch_head_common(values, doc, false)
        }
        "insert-flat-head" => patch_head_common(values, doc, true),
        "insert-cone" => patch_cone(values, doc),
        "insert-nozzle" => patch_nozzle(values, doc),
        "insert-manhole" => patch_manhole(values, doc),
        "insert-vessel-flange" => patch_vessel_flange(values, doc),
        "insert-repad" => patch_repad(values, doc),
        "insert-support" => patch_support(values, doc),
        "insert-tube-bundle" => patch_tube_bundle(values, doc),
        "insert-vertical-support" => patch_vertical_support(values, doc),
        "insert-accessory" => patch_accessory(values, doc),
        "insert-internal" => patch_internal(values, doc),
        "insert-stiffener" => patch_stiffener(values, doc),
        "insert-coil" => patch_coil(values, doc),
        "pv-tech-spec" => patch_tech_spec(values, doc),
        _ => Map::new(),
    };
    if entry.starts_with("insert-") && entry != "insert-repad" {
        let mat_entry = map
            .entry("material".to_string())
            .or_insert_with(|| Value::Object(Map::new()));
        if let Some(obj) = mat_entry.as_object_mut() {
            obj.entry("choices".to_string())
                .or_insert_with(|| json!(ALL_MATERIALS));
        }
    }
    Value::Object(map)
}

/// `dialog-provider::update-fields` 运行时入口。
pub fn update_fields(entry: &str, raw_values: &str) -> Result<String, PluginError> {
    let values: Value = if raw_values.trim().is_empty() {
        json!({})
    } else {
        serde_json::from_str(raw_values).unwrap_or_else(|_| json!({}))
    };
    let doc = store::load().ok().and_then(|s| s.document);
    let reply = patch_fields(entry, &values, doc.as_ref());
    Ok(reply.to_string())
}

#[cfg(test)]
mod tests {
    use super::patch_fields;
    use crate::schema::{Attachment, Document, MainComponent};
    use serde_json::{json, Map};

    fn sample_doc() -> Document {
        let mut doc = Document::default();
        doc.assembly_mut().main_components.push(MainComponent {
            id: "shell_1".into(),
            kind: "shell".into(),
            component: "SHELL_DN1600_c1".into(),
            params: json!({
                "diameter_basis": "ID",
                "diameter_mm": 1600.0,
                "nominal_thickness_mm": 12.0,
                "length_mm": 4000.0,
                "material": "Q345R"
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        doc.assembly_mut().main_components.push(MainComponent {
            id: "head_1".into(),
            kind: "elliptical_head".into(),
            component: "HEAD_EHA_DN1600_c2".into(),
            params: json!({
                "diameter_basis": "ID",
                "diameter_mm": 1600.0,
                "nominal_thickness_mm": 12.0,
                "direction": "+X"
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        doc.assembly_mut().attachments.push(Attachment {
            id: "nozzle_1".into(),
            kind: "nozzle_manhole".into(),
            parent_id: Some("shell_1".into()),
            component: Some("NOZZLE_N1_DN100".into()),
            params: json!({ "tag": "N1", "dn": 100.0 })
                .as_object()
                .cloned()
                .unwrap(),
            extra: Map::new(),
        });
        doc
    }

    #[test]
    fn nozzle_switches_rating_choices_and_head_visibility() {
        let doc = sample_doc();
        let p = patch_fields(
            "insert-nozzle",
            &json!({
                "parent_id": "head_1",
                "dn": 100,
                "flange_standard": "HG/T 20615-2009",
                "pressure_rating": "PN16",
                "with_flange": true
            }),
            Some(&doc),
        );
        assert_eq!(p["radial_offset_mm"]["visible"], json!(true));
        assert_eq!(p["axial_pos_mm"]["visible"], json!(false));
        assert_eq!(p["pressure_rating"]["value"], json!("Class 150"));
        assert_eq!(p["with_gusset"]["visible"], json!(false));
        assert!(p["pipe_od_mm"]["hint"].as_str().unwrap().contains("114.3"));
        assert!(p["with_flange"]["hint"].as_str().unwrap().contains("230"));
    }

    #[test]
    fn repad_hides_position_when_bound_to_nozzle_and_shows_d2_hint() {
        let doc = sample_doc();
        let p = patch_fields(
            "insert-repad",
            &json!({ "parent_id": "shell_1", "nozzle_tag": "N1" }),
            Some(&doc),
        );
        assert_eq!(p["angle_deg"]["visible"], json!(false));
        assert_eq!(p["axial_pos_mm"]["visible"], json!(false));
        assert!(p["repad_od_mm"]["hint"].as_str().unwrap().contains("200"));
    }

    #[test]
    fn vessel_flange_and_support_emit_catalog_hints() {
        let doc = sample_doc();
        let vf = patch_fields(
            "insert-vessel-flange",
            &json!({ "parent_id": "shell_1", "standard": "NB/T 47023-2012", "pressure_mpa": 1.6 }),
            Some(&doc),
        );
        assert_eq!(vf["dn"]["default"], json!(1600.0));
        assert!(vf["dn"]["hint"].as_str().unwrap().contains("命中"));

        let sup = patch_fields(
            "insert-support",
            &json!({ "parent_id": "shell_1", "saddle_type": "BI" }),
            Some(&doc),
        );
        assert!(sup["a_mm"]["hint"].as_str().unwrap().contains("400"));
    }

    #[test]
    fn tech_spec_prefills_saved_chamber_and_emits_tsg21_hint() {
        use crate::schema::Chamber;
        let mut doc = sample_doc();
        doc.tech_spec.vessel_tag = "V-101".into();
        doc.tech_spec.vessel_name = "原料缓冲罐".into();
        doc.tech_spec.chambers.push(Chamber {
            id: "ch_1".into(),
            name: "主腔".into(),
            vessel_category: "II".into(),
            design_pressure_mpa: Some(1.6),
            work_pressure_mpa: Some(1.4),
            design_temp_c: Some(120.0),
            medium: Some("空气".into()),
            medium_group: Some("second".into()),
            toxicity_hazard: Some("mild".into()),
            corrosion_allowance_mm: Some(2.0),
            weld_efficiency: Some(0.85),
            ndt_method: Some("RT".into()),
            ndt_ratio_pct: Some(20.0),
            ndt_grade: Some("III".into()),
            pwht: Some(false),
            test_medium: Some("water".into()),
            test_position: Some("horizontal".into()),
            test_pressure_mpa: Some(2.0),
            extra: Map::new(),
        });

        let p = patch_fields("pv-tech-spec", &json!({}), Some(&doc));
        assert_eq!(p["vessel_tag"]["value"], json!("V-101"));
        assert_eq!(p["chamber_id"]["choices"], json!(["ch_1", "new"]));
        assert_eq!(p["design_pressure_mpa"]["value"], json!(1.6));
        assert_eq!(p["vessel_category_override"]["visible"], json!(false));
        assert!(p["vessel_category_mode"]["hint"]
            .as_str()
            .unwrap()
            .contains("第Ⅱ类"));

        let ov = patch_fields(
            "pv-tech-spec",
            &json!({ "vessel_category_mode": "override" }),
            Some(&doc),
        );
        assert_eq!(ov["vessel_category_override"]["visible"], json!(true));
        assert_eq!(
            ov["vessel_category_override_reason"]["visible"],
            json!(true)
        );
    }

    #[test]
    fn tube_bundle_and_vertical_support_emit_gb151_and_nbt47065_hints() {
        let doc = sample_doc();
        let tb = patch_fields(
            "insert-tube-bundle",
            &json!({ "tube_od_mm": 25 }),
            Some(&doc),
        );
        assert_eq!(tb["parent_id"]["default"], json!("shell_1"));
        assert_eq!(tb["tube_pitch_mm"]["default"], json!(32.0));
        assert!(tb["baffle_thickness_mm"]["hint"]
            .as_str()
            .unwrap()
            .contains("最小折流板厚"));

        let vs = patch_fields(
            "insert-vertical-support",
            &json!({ "support_type": "rigid_ring", "ring_series": "A" }),
            Some(&doc),
        );
        assert_eq!(vs["parent_id"]["default"], json!("shell_1"));
        assert!(vs["ring_series"]["hint"]
            .as_str()
            .unwrap()
            .contains("NB/T 47065.5"));

        // 3D 视口拾取 target_body 自动反查 parent_id
        let vp = patch_fields(
            "insert-nozzle",
            &json!({ "target_body": [{ "name": "HEAD_EHA_DN1600_c2" }] }),
            Some(&doc),
        );
        assert_eq!(vp["parent_id"]["value"], json!("head_1"));
        assert_eq!(vp["radial_offset_mm"]["visible"], json!(true));
    }
}
