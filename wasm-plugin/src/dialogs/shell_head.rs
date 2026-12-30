//! 技术特性表、筒节、封头、平盖与锥壳动态表单联动。

use super::common::{is_vertical_doc, num_val, prefill_bool, prefill_f64, prefill_str, str_val};
use crate::panel;
use crate::query::AssemblyQuery;
use crate::schema::Document;
use crate::store;
use crate::tech_spec;
use serde_json::{json, Map, Value};

/// `insert-shell` 动态联动：
/// - 新建时自动继承上一主构件的直径、壁厚与材质；
/// - 原位编辑（`edit_id` 非空）时提前计算并预告筒径/筒长/壁厚变动将级联更新的下游构件清单。
pub(crate) fn patch_shell(values: &Value, doc: Option<&Document>) -> Map<String, Value> {
    let mut out = Map::new();
    let Some(a) = doc.and_then(|d| d.assembly()) else {
        return out;
    };
    let is_vert = is_vertical_doc(doc);

    if let Some(edit_id) = str_val(values, "edit_id") {
        if let Some(sh) = a.main_components.iter().find(|c| c.id == edit_id) {
            let old_di = sh.params.get("diameter_mm").and_then(|v| v.as_f64());
            let old_len = sh.params.get("length_mm").and_then(|v| v.as_f64());
            let old_thk = sh
                .params
                .get("nominal_thickness_mm")
                .and_then(|v| v.as_f64());

            let new_di = num_val(values, "diameter_mm").or(old_di);
            let new_len = num_val(values, "length_mm").or(old_len);
            let new_thk = num_val(values, "nominal_thickness_mm").or(old_thk);

            let children: Vec<_> = a
                .attachments
                .iter()
                .filter(|t| t.parent_id.as_deref() == Some(edit_id))
                .collect();

            if let (Some(od), Some(nd)) = (old_di, new_di) {
                if (nd - od).abs() >= 1e-3 {
                    let head_cnt = a
                        .main_components
                        .iter()
                        .filter(|c| {
                            matches!(
                                c.kind.as_str(),
                                "elliptical_head"
                                    | "spherical_head"
                                    | "dished_head"
                                    | "flat_head"
                            ) && c
                                .params
                                .get("diameter_mm")
                                .and_then(|v| v.as_f64())
                                .map(|d| (d - od).abs() < 1e-3)
                                .unwrap_or(false)
                        })
                        .count();
                    let lining_cnt = children.iter().filter(|t| t.kind == "lining").count();
                    let other_att_cnt = children.len().saturating_sub(lining_cnt);
                    out.insert(
                        "diameter_mm".into(),
                        json!({
                            "hint": format!(
                                "原位改径 {od:.0} → {nd:.0} mm：提交后将自动级联更新 {head_cnt} 件同径封头、{other_att_cnt} 件挂靠件、{lining_cnt} 套内衬（长任务一次完成）"
                            )
                        }),
                    );
                }
            }

            if let (Some(ol), Some(nl)) = (old_len, new_len) {
                if (nl - ol).abs() >= 1e-3 {
                    let right_ref_cnt = children
                        .iter()
                        .filter(|t| {
                            t.params
                                .get("axial_ref")
                                .or_else(|| t.params.get("ref_end"))
                                .and_then(|v| v.as_str())
                                == Some("right_tl")
                        })
                        .count();
                    let full_span_cnt = children
                        .iter()
                        .filter(|t| {
                            matches!(t.kind.as_str(), "lining" | "tube_bundle" | "heating_coil")
                        })
                        .count();
                    let axis_name = if is_vert { "高度" } else { "长度" };
                    out.insert(
                        "length_mm".into(),
                        json!({
                            "hint": format!(
                                "原位改{axis_name} {ol:.0} → {nl:.0} mm：将自动平移后续串联主件，并联动重算 {right_ref_cnt} 件上/右切线定位件与 {full_span_cnt} 件内衬/管束"
                            )
                        }),
                    );
                }
            }

            if let (Some(ot), Some(nt)) = (old_thk, new_thk) {
                if (nt - ot).abs() >= 1e-3 {
                    let od_dep_cnt = children
                        .iter()
                        .filter(|t| {
                            matches!(
                                t.kind.as_str(),
                                "saddle"
                                    | "vertical_support"
                                    | "nozzle_manhole"
                                    | "repad"
                                    | "stiffener_ring"
                                    | "lining"
                            )
                        })
                        .count();
                    out.insert(
                        "nominal_thickness_mm".into(),
                        json!({
                            "hint": format!(
                                "原位改壁厚 {ot:.1} → {nt:.1} mm：将同步校核并级联更新 {od_dep_cnt} 件壳体外径依赖构件（支座/管口/补强/内衬）"
                            )
                        }),
                    );
                }
            }
            return out;
        }
    }

    // 新建筒节时继承上一主构件规格
    let q = AssemblyQuery::new(doc);
    if let Some(prev) = q.last_shell_or_any() {
        let basis = prev
            .params
            .get("diameter_basis")
            .and_then(|v| v.as_str())
            .unwrap_or("ID");
        let dia = prev.params.get("diameter_mm").and_then(|v| v.as_f64());
        let thk = prev
            .params
            .get("nominal_thickness_mm")
            .or_else(|| prev.params.get("thickness_mm"))
            .and_then(|v| v.as_f64());
        let mat = prev
            .params
            .get("material")
            .and_then(|v| v.as_str())
            .unwrap_or("Q345R");
        prefill_str(&mut out, values, "diameter_basis", basis);
        prefill_f64(&mut out, values, "diameter_mm", dia);
        prefill_f64(&mut out, values, "nominal_thickness_mm", thk);
        prefill_str(&mut out, values, "material", mat);
        if let Some(d) = dia {
            let entry = out
                .entry("diameter_mm".to_string())
                .or_insert_with(|| Value::Object(Map::new()));
            if let Some(obj) = entry.as_object_mut() {
                obj.insert(
                    "hint".into(),
                    json!(format!(
                        "已继承 {} 的直径 DN{d:.0}（{mat}），可直接修改或确认串联",
                        prev.id
                    )),
                );
            }
        }
    }
    if is_vert {
        out.insert(
            "length_mm".into(),
            json!({ "hint": "立式容器沿 +Z 轴高度方向串联" }),
        );
    }
    out
}

pub(crate) fn patch_tech_spec(values: &Value, doc: Option<&Document>) -> Map<String, Value> {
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
    cid_patch.insert(
        "hint".into(),
        json!(format!(
            "已有腔体：{}（选 new 新增腔体）",
            chamber_choices.join(" / ")
        )),
    );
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
    // 检测是否刚从另一腔体切换过来（当前 chamber_name 仍属于其他已存腔体），此时强制刷新新腔体参数，防止串写。
    let cur_ch_name = str_val(values, "chamber_name");
    let switched_chamber = saved_ch
        .map(|ch| {
            cur_ch_name
                .map(|nm| {
                    nm != ch.name
                        && ts
                            .map(|t| t.chambers.iter().any(|other| other.id != ch.id && other.name == nm))
                            .unwrap_or(false)
                })
                .unwrap_or(false)
        })
        .unwrap_or(false);
    let empty_vals = Value::Object(Map::new());
    let fill_vals = if switched_chamber { &empty_vals } else { values };
    if !is_delete {
        if let Some(ch) = saved_ch {
            prefill_str(&mut out, fill_vals, "chamber_name", &ch.name);
            prefill_f64(
                &mut out,
                fill_vals,
                "design_pressure_mpa",
                ch.design_pressure_mpa,
            );
            prefill_f64(&mut out, fill_vals, "work_pressure_mpa", ch.work_pressure_mpa);
            prefill_f64(&mut out, fill_vals, "design_temp_c", ch.design_temp_c);
            if let Some(ref m) = ch.medium {
                prefill_str(&mut out, fill_vals, "medium", m);
            }
            if let Some(ref mg) = ch.medium_group {
                prefill_str(&mut out, fill_vals, "medium_group", mg);
            }
            if let Some(ref tox) = ch.toxicity_hazard {
                prefill_str(&mut out, fill_vals, "toxicity_hazard", tox);
            }
            prefill_f64(
                &mut out,
                fill_vals,
                "chamber_volume_m3",
                ch.extra.get("volume_m3").and_then(|v| v.as_f64()),
            );
            prefill_f64(
                &mut out,
                fill_vals,
                "corrosion_allowance_mm",
                ch.corrosion_allowance_mm,
            );
            prefill_f64(&mut out, fill_vals, "weld_efficiency", ch.weld_efficiency);
            if let Some(ref ndt) = ch.ndt_method {
                prefill_str(&mut out, fill_vals, "ndt_method", ndt);
            }
            prefill_f64(&mut out, fill_vals, "ndt_ratio_pct", ch.ndt_ratio_pct);
            if let Some(ref g) = ch.ndt_grade {
                prefill_str(&mut out, fill_vals, "ndt_grade", g);
            }
            prefill_bool(&mut out, fill_vals, "pwht", ch.pwht);
            if let Some(ref tm) = ch.test_medium {
                prefill_str(&mut out, fill_vals, "test_medium", tm);
            }
            if let Some(ref tp) = ch.test_position {
                prefill_str(&mut out, fill_vals, "test_position", tp);
            }
            prefill_f64(&mut out, fill_vals, "test_pressure_mpa", ch.test_pressure_mpa);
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

pub(crate) fn patch_head_common(
    values: &Value,
    doc: Option<&Document>,
    is_flat: bool,
) -> Map<String, Value> {
    let mut out = Map::new();
    let q = AssemblyQuery::new(doc);
    if q.assembly().is_none() {
        return out;
    }
    let last_shell = q.last_shell_or_any();
    let has_left_head = q.has_head_direction(true);
    let has_right_head = q.has_head_direction(false);
    let rec_dir = if !has_left_head { "-X" } else { "+X" };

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

pub(crate) fn patch_cone(values: &Value, doc: Option<&Document>) -> Map<String, Value> {
    let mut out = Map::new();
    let q = AssemblyQuery::new(doc);
    let Some(sh) = q.last_shell() else {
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
        let entry = out
            .entry("large_diameter_mm".to_string())
            .or_insert_with(|| Value::Object(Map::new()));
        if let Some(obj) = entry.as_object_mut() {
            obj.insert("default".into(), json!(d));
            obj.insert(
                "hint".into(),
                json!(format!("自动继承 {} 大端直径 DN{d:.0}（可手动修改）", sh.id)),
            );
        }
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

pub(crate) fn patch_init(values: &Value, doc: Option<&Document>) -> Map<String, Value> {
    let mut out = Map::new();
    let Some(a) = doc.and_then(|d| d.assembly()) else {
        out.insert("confirm_rotate".into(), json!({ "visible": false }));
        return out;
    };
    let existing_count = a.main_components.len() + a.attachments.len();
    let cur_orient = if a.orientation.eq_ignore_ascii_case("vertical") {
        "vertical"
    } else {
        "horizontal"
    };
    let target_orient = str_val(values, "orientation").unwrap_or(cur_orient);
    if str_val(values, "orientation").is_none() {
        out.insert(
            "orientation".into(),
            json!({ "default": cur_orient, "value": cur_orient }),
        );
    }
    let switching = existing_count > 0 && !target_orient.eq_ignore_ascii_case(cur_orient);
    let mut rot_patch = Map::new();
    rot_patch.insert("visible".into(), json!(switching));
    if switching {
        let dir_cn = if target_orient.eq_ignore_ascii_case("vertical") {
            "卧式 → 立式（绕 Y 轴 -90°）"
        } else {
            "立式 → 卧式（绕 Y 轴 +90°）"
        };
        rot_patch.insert(
            "hint".into(),
            json!(format!(
                "当前装配已有 {existing_count} 件受管构件；勾选此项将整体旋转全部受管几何体：{dir_cn}"
            )),
        );
    }
    out.insert("confirm_rotate".into(), Value::Object(rot_patch));
    out
}

pub(crate) fn patch_delete(values: &Value, doc: Option<&Document>) -> Map<String, Value> {
    let mut out = Map::new();
    let Some(a) = doc.and_then(|d| d.assembly()) else {
        out.insert(
            "id".into(),
            json!({ "hint": "当前尚无已纳管构件，无需删除" }),
        );
        out.insert("cascade_attachments".into(), json!({ "visible": false }));
        return out;
    };

    let mut ids: Vec<String> = Vec::with_capacity(a.main_components.len() + a.attachments.len());
    for c in &a.main_components {
        ids.push(c.id.clone());
    }
    for t in &a.attachments {
        ids.push(t.id.clone());
    }
    if ids.is_empty() {
        out.insert("id".into(), json!({ "hint": "当前装配暂无可删除构件" }));
        out.insert("cascade_attachments".into(), json!({ "visible": false }));
        return out;
    }

    let pref_row = str_val(values, "row")
        .map(str::to_string)
        .filter(|r| ids.iter().any(|id| id == r))
        .or_else(|| {
            store::pref_get_str("last_selected_row")
                .filter(|r| ids.iter().any(|id| id == r))
        });
    let default_id = pref_row
        .or_else(|| ids.last().cloned())
        .unwrap_or_else(|| ids[0].clone());
    let cur_id = str_val(values, "id")
        .map(str::to_string)
        .unwrap_or_else(|| default_id.clone());

    let mut id_patch = Map::new();
    id_patch.insert("choices".into(), json!(ids));
    id_patch.insert("default".into(), json!(default_id));
    if str_val(values, "id").is_none() {
        id_patch.insert("value".into(), json!(default_id));
    }

    let is_main = a.main_components.iter().any(|c| c.id == cur_id);
    let children: Vec<String> = if is_main {
        a.attachments
            .iter()
            .filter(|t| t.parent_id.as_deref() == Some(cur_id.as_str()))
            .map(|t| t.id.clone())
            .collect()
    } else {
        Vec::new()
    };

    if is_main && !children.is_empty() {
        id_patch.insert(
            "hint".into(),
            json!(format!(
                "主构件 {cur_id} 挂靠有 {} 件附属件（{}），需勾选下方「级联删除」才会一并移除",
                children.len(),
                children.join("、")
            )),
        );
        out.insert(
            "cascade_attachments".into(),
            json!({
                "visible": true,
                "hint": format!("勾选后将连同 {} 等 {} 件附属件一并安全删除", children[0], children.len())
            }),
        );
    } else if is_main {
        id_patch.insert(
            "hint".into(),
            json!(format!("主构件 {cur_id} 无挂靠附属件，删除后将自动重排剩余串联布局")),
        );
        out.insert("cascade_attachments".into(), json!({ "visible": false }));
    } else {
        id_patch.insert(
            "hint".into(),
            json!(format!("附属件 {cur_id}：删除时同步清理 CAD 组件、开孔特征与焊缝")),
        );
        out.insert("cascade_attachments".into(), json!({ "visible": false }));
    }
    out.insert("id".into(), Value::Object(id_patch));
    out
}

pub(super) fn patch_inspect(values: &Value, doc: Option<&Document>) -> Map<String, Value> {
    let mut out = Map::new();
    let Some(a) = doc.and_then(|d| d.assembly()) else {
        out.insert(
            "target_row".into(),
            json!({ "hint": "当前尚无已纳管设备构件，请先插入筒节或运行向导" }),
        );
        return out;
    };

    let mut ids: Vec<String> = Vec::with_capacity(1 + a.main_components.len() + a.attachments.len());
    ids.push(a.id.clone());
    for c in &a.main_components {
        ids.push(c.id.clone());
    }
    for t in &a.attachments {
        ids.push(t.id.clone());
    }
    let pref_row = store::pref_get_str("panel_edit_row")
        .or_else(|| store::pref_get_str("last_selected_row"))
        .filter(|r| ids.iter().any(|id| id == r));
    let default_row = pref_row
        .or_else(|| a.main_components.first().map(|c| c.id.clone()))
        .unwrap_or_else(|| a.id.clone());
    let cur_row = str_val(values, "row")
        .or_else(|| str_val(values, "target_row"))
        .map(str::to_string)
        .filter(|r| ids.iter().any(|id| id == r))
        .unwrap_or_else(|| default_row.clone());

    out.insert(
        "target_row".into(),
        json!({
            "choices": ids,
            "default": default_row,
            "hint": format!("当前选中 {cur_row}；勾选「打开参数编辑弹窗」可直接回填修改"),
        }),
    );
    out
}
