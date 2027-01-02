//! 只读国标/行标数据速查入口（`pv-catalog-lookup`）与集成测试。

use super::*;
use crate::craft::plugin::types::PluginError;
use serde_json::{json, Value};

/// 读取字符串参数并去除首尾空白，空值回落到默认值。
fn lookup_text<'a>(params: &'a Value, k: &str, d: &'a str) -> &'a str {
    params
        .get(k)
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(d)
}

/// 只读国标/行标数据速查入口（`pv-catalog-lookup`）。
pub fn lookup(params: &Value) -> Result<Value, PluginError> {
    let kind = params
        .get("kind")
        .and_then(|v| v.as_str())
        .unwrap_or("hx_tube")
        .trim()
        .to_ascii_lowercase();
    let num = |k: &str, d: f64| params.get(k).and_then(|v| v.as_f64()).unwrap_or(d);

    match kind.as_str() {
        "hx_tube" => {
            let tube_od = num("tube_od_mm", 25.0);
            let shell_dn = num("shell_dn_mm", 1200.0);
            let span = num("unsupported_span_mm", 600.0);
            let grade = lookup_text(params, "grade", "I");
            let pitch = find_gb151_tube_pitch(tube_od).ok_or_else(|| {
                crate::error::invalid(
                    "tube_od_mm",
                    format!("未命中 GB/T 151-2026 换热管外径 Φ{tube_od}（支持 Φ10~Φ57 标准管径）"),
                )
            })?;
            let baffle_min = gb151_baffle_min_thickness_mm(shell_dn, span);
            let tie_rod = find_gb151_tie_rod(tube_od, shell_dn);
            let hole_tol = find_gb151_tubesheet_hole_tolerance(tube_od, grade, span);
            Ok(json!({
                "ok": true,
                "kind": "hx_tube",
                "standard": pitch.standard,
                "tube_od_mm": pitch.tube_od_mm,
                "min_pitch_mm": pitch.min_pitch_mm,
                "partition_adjacent_pitch_mm": pitch.partition_adjacent_pitch_mm,
                "u_bend_min_radius_mm": pitch.u_bend_min_radius_mm,
                "baffle_min_thickness_mm": baffle_min,
                "tie_rod": tie_rod,
                "hole_tolerance": hole_tol,
            }))
        }
        "elbow" => {
            let dn = num("dn", 100.0);
            let rkind = lookup_text(params, "radius_kind", "LR");
            let bend_r = elbow_bend_radius_mm(dn, rkind);
            let spec = find_elbow(dn.round().max(0.0) as u32);
            Ok(json!({
                "ok": true,
                "kind": "elbow",
                "standard": "GB/T 12459-2025",
                "dn": dn.round() as u32,
                "radius_kind": if rkind.eq_ignore_ascii_case("SR") { "SR" } else { "LR" },
                "bend_radius_mm": bend_r,
                "spec": spec,
            }))
        }
        "safety_valve" => {
            let dn = num("dn", 50.0).round().max(1.0) as u32;
            let pn = num("pn_bar", 16.0).round().max(1.0) as u32;
            let rec = find_safety_valve(dn, pn).ok_or_else(|| {
                crate::error::invalid("pn_bar", format!("未命中安全阀标准档位（DN{dn}, PN{pn}）"))
            })?;
            Ok(json!({
                "ok": true,
                "kind": "safety_valve",
                "record": rec,
            }))
        }
        "rupture_disc" => {
            let dn = num("dn", 100.0).round().max(1.0) as u32;
            let pn = num("pn_bar", 16.0).round().max(1.0) as u32;
            let rec = find_rupture_disc(dn, pn).ok_or_else(|| {
                crate::error::invalid("pn_bar", format!("未命中爆破片标准档位（DN{dn}, PN{pn}）"))
            })?;
            Ok(json!({
                "ok": true,
                "kind": "rupture_disc",
                "record": rec,
            }))
        }
        "breather_arrestor" => {
            let dev = lookup_text(params, "device_kind", "BREATHER");
            let dn = num("dn", 100.0).round().max(1.0) as u32;
            let rec = find_breather_arrestor(dev, dn).ok_or_else(|| {
                crate::error::invalid(
                    "device_kind",
                    format!("未知呼吸阀/阻火器类型 {dev}（支持 BREATHER / ARRESTOR / COMBINED）"),
                )
            })?;
            Ok(json!({
                "ok": true,
                "kind": "breather_arrestor",
                "record": rec,
            }))
        }
        "material" => {
            let grade = lookup_text(params, "grade", "Q345R");
            let host = host_material(grade)?;
            let rho = density_kg_m3(grade);
            let crmo = is_crmo_steel(grade);
            let metal = lookup_material(grade).map(|m| {
                json!({
                    "grade": m.grade,
                    "category": m.category,
                    "standard": m.standard,
                    "density_kg_m3": m.density_kg_m3,
                    "is_crmo": m.is_crmo,
                })
            });
            let lin = lining_spec(grade).or_else(|| lookup_lining(grade));
            let lining_json = lin.map(|l| {
                json!({
                    "code": l.code,
                    "name_cn": l.name_cn,
                    "standard": l.standard,
                    "default_thickness_mm": l.default_thickness_mm,
                    "density_kg_m3": l.density_kg_m3,
                    "max_temp_c": l.max_temp_c,
                    "vacuum_safe": l.vacuum_safe,
                    "vent_hole_allowed": l.vent_hole_allowed,
                })
            });
            let vent = lin.and_then(|l| find_vent_hole_boss(l.code)).map(|v| {
                json!({
                    "lining_code": v.lining_code,
                    "vent_hole_allowed": v.vent_hole_allowed,
                    "hole_dia_mm": v.hole_dia_mm,
                    "boss_spec": v.boss_spec,
                    "unit_weight_kg": v.unit_weight_kg,
                })
            });
            let bolt_extra = lin.map(|_| lining_flange_bolt_extra_mm(num("dn", 100.0)));
            Ok(json!({
                "ok": true,
                "kind": "material",
                "grade": grade,
                "host_material": host,
                "density_kg_m3": rho,
                "is_crmo": crmo,
                "metal": metal,
                "lining": lining_json,
                "vent_hole_boss": vent,
                "flange_bolt_extra_mm": bolt_extra,
            }))
        }
        "rigid_ring" => {
            let series = lookup_text(params, "series", "A");
            let dn = num("dn", 2000.0);
            crate::standards::spec::validate_rigid_ring_di(dn)?;
            let rr = ring_support_dims(series, dn);
            Ok(json!({
                "ok": true,
                "kind": "rigid_ring",
                "standard": "NB/T 47065.5-2018",
                "series": rr.series,
                "di_mm": rr.di_mm,
                "ring_width_mm": rr.ring_width_mm,
                "height_h_mm": rr.height_h_mm,
                "ring_thk_mm": rr.ring_thk_mm,
                "ear_count": rr.ear_count,
                "bolt_dia_mm": rr.bolt_dia_mm,
                "mass_kg": rr.mass_kg,
            }))
        }
        "handhole" => {
            let std = lookup_text(params, "standard", "HG/T 21530-2014");
            let dn = num("dn", 250.0);
            let rating = lookup_text(params, "rating", "PN16");
            let hh = handhole_dims(std, dn, rating);
            if !crate::standards::data::parts_ext_data::handhole_combo_ok(std, dn, rating) {
                return Err(crate::error::invalid(
                    "dn",
                    format!("{std} 标准表没有 DN{dn:.0} / {rating} 组合；手孔仅 DN150/250，PN 按标准表"),
                ));
            }
            Ok(json!({
                "ok": true,
                "kind": "handhole",
                "standard": hh.standard,
                "dn": hh.dn,
                "rating": hh.rating,
                "pipe_od_mm": hh.pipe_od_mm,
                "pipe_wall_mm": hh.pipe_wall_mm,
                "flange_od_mm": hh.flange_od_mm,
                "flange_thk_mm": hh.flange_thk_mm,
                "cover_thk_mm": hh.cover_thk_mm,
                "bolt_circle_mm": hh.bolt_circle_mm,
                "bolt_hole_mm": hh.bolt_hole_mm,
                "bolt_count": hh.bolt_count,
                "bolt_dia_mm": hh.bolt_dia_mm,
                "bolt_len_mm": hh.bolt_len_mm,
                "h1_mm": hh.h1_mm,
                "h2_mm": hh.h2_mm,
            }))
        }
        "ax_lug" => {
            let load_ton = num("load_ton", 10.0);
            crate::standards::spec::validate_lifting_lug_spec("AX", load_ton)?;
            let ax = ax_trunnion_lug_dims(load_ton);
            Ok(json!({
                "ok": true,
                "kind": "ax_lug",
                "standard": "HG/T 21574-2018",
                "load_ton": ax.load_ton,
                "pipe_od_mm": ax.pipe_od_mm,
                "pipe_thk_mm": ax.pipe_thk_mm,
                "length_l_mm": ax.length_l_mm,
                "end_plate_od_mm": ax.end_plate_od_mm,
                "end_plate_thk_mm": ax.end_plate_thk_mm,
                "pad_od_mm": ax.pad_od_mm,
                "pad_thk_mm": ax.pad_thk_mm,
            }))
        }
        "pwht" => {
            let grade = lookup_text(params, "grade", "Q345R");
            let thk = num("thickness_mm", 34.0);
            let design_temp_c = params.get("design_temp_c").and_then(|v| v.as_f64());
            let stress_corrosion = params
                .get("stress_corrosion")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let extreme_hazard = params
                .get("extreme_hazard")
                .and_then(|v| v.as_bool())
                .unwrap_or_else(|| {
                    params.get("toxicity_hazard").and_then(|v| v.as_str()) == Some("extreme")
                });
            let preheated_100c = params
                .get("preheated_100c")
                .or_else(|| params.get("preheat_100c"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let ctx = PwhtContext {
                design_temp_c,
                stress_corrosion,
                extreme_hazard,
                preheated_100c,
            };
            let rule = gb150_pwht_rule(grade);
            let required = gb150_pwht_required_with_context(grade, thk, ctx);
            let threshold_mm = gb150_pwht_threshold_mm(grade, ctx);
            let conclusion = match required {
                Some(true) if stress_corrosion => {
                    "GB/T 150.4-2024 8.4.3 b) 设计文件注明有应力腐蚀，必须进行 PWHT"
                }
                Some(true) if extreme_hazard => {
                    "GB/T 150.4-2024 8.4.3 c) 盛装毒性为极度危害介质的非合金钢/低合金钢制压力容器，必须进行 PWHT"
                }
                Some(true) => "必须进行焊后消除应力热处理 (PWHT)",
                Some(false) => "按 GB/T 150.4-2024 表 4 / 8.4.3 / 8.4.6（非应力腐蚀/不预热口径）可免除 PWHT",
                None => "未收录牌号或缺少设计温度，须按 GB/T 150.4-2024 表 4 原文人工核定",
            };
            Ok(json!({
                "ok": true,
                "kind": "pwht",
                "standard": "GB/T 150.4-2024 表 4 / 8.4.3 / 8.4.6",
                "grade": grade,
                "thickness_mm": thk,
                "design_temp_c": design_temp_c,
                "stress_corrosion": stress_corrosion,
                "extreme_hazard": extreme_hazard,
                "preheated_100c": preheated_100c,
                "rule": rule,
                "threshold_mm": threshold_mm,
                "pwht_required": required,
                "conclusion": conclusion,
            }))
        }
        "skirt_chair" => {
            let bolt = lookup_text(params, "bolt_spec", "M36");
            let rec = find_skirt_chair_dim(bolt).ok_or_else(|| {
                crate::error::invalid(
                    "bolt_spec",
                    format!("未命中地脚螺栓规格 {bolt}（支持 M24~M90 共 12 档）"),
                )
            })?;
            Ok(json!({
                "ok": true,
                "kind": "skirt_chair",
                "standard": "NB/T 47041-2014",
                "record": rec,
            }))
        }
        "groove" => {
            let std_f = params.get("weld_standard").and_then(|v| v.as_str());
            let gtype = lookup_text(params, "groove_type", "SingleV");
            let thk = num("thickness_mm", 16.0);
            let rec = recommend_gb985_groove(std_f, gtype, thk).ok_or_else(|| {
                crate::error::invalid(
                    "thickness_mm",
                    format!("未命中 GB/T 985.1-2008 推荐坡口（型式 {gtype}, 厚度 {thk} mm）"),
                )
            })?;
            Ok(json!({
                "ok": true,
                "kind": "groove",
                "record": rec,
            }))
        }
        "flange" => {
            let std = lookup_text(params, "standard", "HG/T 20592-2009");
            let ftype = lookup_text(params, "flange_type", "WN");
            let rating = lookup_text(params, "rating", "PN16");
            let dn = num("dn", 100.0);
            let pod = pipe_od(dn, "A").unwrap_or(dn + 14.0);
            let dims = flange_dims_by_type(std, ftype, rating, dn, pod);
            let mass_kg = crate::standards::data::vcad_flange_data::parse_rating_x10(rating)
                .and_then(|(rat_x10, rat_is_class)| {
                    let fcode = crate::standards::data::vcad_flange_data::parse_ftype_code(ftype)?;
                    let is_cls = rat_is_class
                        || std.to_ascii_uppercase().contains("20615")
                        || std.to_ascii_uppercase().contains("20623");
                    let scode = crate::standards::data::vcad_flange_data::parse_std_code(std, is_cls, dn)?;
                    crate::standards::data::vcad_flange_data::lookup(
                        scode,
                        fcode,
                        rat_x10,
                        dn.round().clamp(1.0, u16::MAX as f64) as u16,
                    )
                })
                .map(|r| r.mass_kg as f64);
            Ok(json!({
                "ok": true,
                "kind": "flange",
                "standard": std,
                "flange_type": ftype,
                "rating": rating,
                "dn": dn,
                "od_mm": dims.od_mm,
                "thickness_mm": dims.thickness_mm,
                "rf_od_mm": dims.rf_od_mm,
                "rf_height_mm": dims.rf_height_mm,
                "bolt_circle_mm": dims.bolt_circle_mm,
                "bolt_hole_mm": dims.bolt_hole_mm,
                "bolt_count": dims.bolt_count,
                "hub_od_mm": dims.hub_od_mm,
                "hub_height_mm": dims.hub_height_mm,
                "mass_kg": mass_kg,
            }))
        }
        "vessel_gasket" => {
            let std_f = lookup_text(params, "standard", "NB/T 47023-2012");
            let gtype = lookup_text(params, "gasket_type", "auto");
            let pn_mpa = num("pressure_mpa", 1.6);
            let dn = num("dn", 1000.0);
            let g = if gtype.eq_ignore_ascii_case("metal_jacketed")
                || std_f.contains("47026")
            {
                crate::standards::data::flange_ext_data::nbt47026_metal_jacketed_gasket(
                    pn_mpa, dn,
                )
            } else {
                crate::standards::data::flange_ext_data::nbt47024_gasket_for_std(
                    std_f, pn_mpa, dn,
                )
            }
            .ok_or_else(|| {
                crate::error::invalid(
                    "dn",
                    format!("未命中容器法兰垫片（DN{dn:.0} @ PN{pn_mpa:.2} MPa）"),
                )
            })?;
            Ok(json!({
                "ok": true,
                "kind": "vessel_gasket",
                "standard": g.standard,
                "dn": g.dn,
                "pn_mpa": g.pn_mpa,
                "inner_d_mm": g.inner_d_mm,
                "outer_d_mm": g.outer_d_mm,
                "thickness_mm": g.thickness_mm,
                "unit_weight_kg": g.unit_weight_kg,
            }))
        }
        "head" => {
            let head_type = lookup_text(params, "head_type", "EHA");
            let dn = num("dn", 2000.0);
            let thk = num("thickness_mm", 12.0);
            let h2_ov = params.get("h2_mm").and_then(|v| v.as_f64());
            let grade = lookup_text(params, "grade", "Q345R");
            let rho = params
                .get("density_kg_m3")
                .and_then(|v| v.as_f64())
                .unwrap_or_else(|| density_kg_m3(grade));
            let spec = head_standard_spec(head_type, dn, thk, h2_ov, rho).ok_or_else(|| {
                crate::error::invalid(
                    "head_type",
                    format!("不支持的封头型式 {head_type}（支持 EHA / EHB / THA / SDH / HHA）或尺寸无效"),
                )
            })?;
            Ok(json!({
                "ok": true,
                "kind": "head",
                "record": spec,
            }))
        }
        "repad" => {
            let dn = num("dn", 150.0);
            let thk = num("thickness_mm", 12.0);
            let grade = lookup_text(params, "grade", "Q345R");
            let rho = params
                .get("density_kg_m3")
                .and_then(|v| v.as_f64())
                .unwrap_or_else(|| density_kg_m3(grade));
            let spec = repad_standard_spec(dn, thk, rho).ok_or_else(|| {
                crate::error::invalid(
                    "dn",
                    format!("未命中 NB/T 11025-2022 补强圈标准规格 DN{dn:.0}（支持 DN50~DN600 共 16 档）"),
                )
            })?;
            Ok(json!({
                "ok": true,
                "kind": "repad",
                "record": spec,
            }))
        }
        "sight_glass" => {
            let std = lookup_text(params, "standard", "NB/T 47017-2011");
            let dn = num("dn", 100.0);
            let rating = lookup_text(params, "rating", "PN1.0");
            let spec = find_sight_glass_spec(std, dn, rating).ok_or_else(|| {
                crate::error::invalid(
                    "dn",
                    format!("未命中视镜标准规格（{std} DN{dn:.0} {rating}）"),
                )
            })?;
            Ok(json!({
                "ok": true,
                "kind": "sight_glass",
                "record": spec,
            }))
        }
        "structural_steel" => {
            let desig_opt = params
                .get("designation")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let family_opt = params
                .get("family")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            if let Some(desig) = desig_opt {
                let spec = find_structural_steel(desig).ok_or_else(|| {
                    crate::error::invalid(
                        "designation",
                        format!("未命中热轧型钢型号 {desig}（支持 GB/T 706 槽钢/工字钢/等边角钢 与 GB/T 11263 H型钢，如 [14a / I20a / L75x6 / HW200x200）"),
                    )
                })?;
                Ok(json!({
                    "ok": true,
                    "kind": "structural_steel",
                    "record": spec,
                }))
            } else if let Some(fam) = family_opt {
                let items = crate::standards::data::structural_steel_data::list_structural_steel_by_category(fam);
                if items.is_empty() {
                    return Err(crate::error::invalid(
                        "family",
                        format!("未知型钢类别 {fam}（支持 CHANNEL / IBEAM / ANGLE / HBEAM）"),
                    ));
                }
                Ok(json!({
                    "ok": true,
                    "kind": "structural_steel",
                    "family": fam.to_ascii_uppercase(),
                    "count": items.len(),
                    "records": items,
                }))
            } else {
                Err(crate::error::invalid(
                    "designation",
                    "查询热轧型钢请传 designation（如 [14a / I20a / L75x6 / HW200x200）或传 family（CHANNEL / IBEAM / ANGLE / HBEAM）",
                ))
            }
        }
        "tee" => {
            let dn = num("dn", 100.0).round().max(1.0) as u32;
            let spec = find_tee(dn).ok_or_else(|| {
                crate::error::invalid("dn", format!("未命中 GB/T 12459-2025 等径三通规格 DN{dn}"))
            })?;
            Ok(json!({
                "ok": true,
                "kind": "tee",
                "record": spec,
            }))
        }
        "reducer" => {
            let large_dn = num("large_dn", 150.0).round().max(1.0) as u32;
            let small_dn = num("small_dn", 100.0).round().max(1.0) as u32;
            let spec = find_reducer(large_dn, small_dn).ok_or_else(|| {
                crate::error::invalid(
                    "large_dn",
                    format!("未命中 GB/T 12459-2025 异径管规格 DN{large_dn}×DN{small_dn}"),
                )
            })?;
            Ok(json!({
                "ok": true,
                "kind": "reducer",
                "record": spec,
            }))
        }
        "pipe_cap" => {
            let dn = num("dn", 100.0).round().max(1.0) as u32;
            let spec = find_pipe_cap(dn).ok_or_else(|| {
                crate::error::invalid("dn", format!("未命中 GB/T 12459-2025 对焊管帽规格 DN{dn}"))
            })?;
            Ok(json!({
                "ok": true,
                "kind": "pipe_cap",
                "record": spec,
            }))
        }
        "spectacle_blind" => {
            let dn = num("dn", 100.0).round().max(1.0) as u32;
            let pn = num("pn_bar", 16.0).round().max(1.0) as u32;
            let spec = find_spectacle_blind(dn, pn).ok_or_else(|| {
                crate::error::invalid(
                    "dn",
                    format!("未命中 HG/T 21547-2016 8字盲板规格（DN{dn}, PN{pn}）"),
                )
            })?;
            Ok(json!({
                "ok": true,
                "kind": "spectacle_blind",
                "record": spec,
            }))
        }
        "pipe_gasket" => {
            let gkind = lookup_text(params, "gasket_kind", "SPIRAL_D");
            let dn = num("dn", 100.0).round().max(1.0) as u32;
            let pn = num("pn_bar", 16.0).round().max(1.0) as u32;
            let spec = find_pipe_flange_gasket(gkind, dn, pn).ok_or_else(|| {
                crate::error::invalid(
                    "dn",
                    format!("未命中管法兰垫片规格（{gkind}, DN{dn}, PN{pn}）"),
                )
            })?;
            Ok(json!({
                "ok": true,
                "kind": "pipe_gasket",
                "record": spec,
            }))
        }
        "support_pad" => {
            let stype = lookup_text(params, "support_type", "ear_lug").to_ascii_lowercase();
            let model = lookup_text(params, "model", "B5");
            let dn = num("dn", 1600.0);
            match stype.as_str() {
                "ear_lug" | "lug" => {
                    let d = ear_lug_dims(model);
                    Ok(json!({
                        "ok": true,
                        "kind": "support_pad",
                        "standard": "NB/T 47065.3-2018",
                        "support_type": "ear_lug",
                        "model": model,
                        "pad_width_mm": d.pad_width_mm,
                        "pad_height_mm": d.pad_height_mm,
                        "pad_thk_mm": d.pad_thk_mm,
                        "base_width_mm": d.base_width_mm,
                        "base_depth_mm": d.base_depth_mm,
                        "base_thk_mm": d.base_thk_mm,
                        "bolt_hole_mm": d.bolt_hole_mm,
                    }))
                }
                "leg" | "leg_support" => {
                    let d = leg_support_dims_for(model, dn);
                    Ok(json!({
                        "ok": true,
                        "kind": "support_pad",
                        "standard": "NB/T 47065.2-2018",
                        "support_type": "leg_support",
                        "model": model,
                        "dn_mm": dn,
                        "leg_count": d.count,
                        "pad_width_mm": d.wear_w_mm,
                        "pad_height_mm": d.wear_h_mm,
                        "base_width_mm": d.base_width_mm,
                        "base_thk_mm": d.base_thk_mm,
                        "bolt_hole_mm": d.bolt_hole_mm,
                    }))
                }
                "bracket" | "bracket_support" => {
                    let d = bracket_support_dims(model, dn);
                    Ok(json!({
                        "ok": true,
                        "kind": "support_pad",
                        "standard": "NB/T 47065.4-2018",
                        "support_type": "bracket_support",
                        "model": model,
                        "dn_mm": dn,
                        "pad_width_mm": d.pad_w_mm,
                        "pad_height_mm": d.pad_h_mm,
                        "pad_thk_mm": d.pad_thk_mm,
                        "base_l_mm": d.base_l_mm,
                        "base_b_mm": d.base_b_mm,
                        "base_thk_mm": d.base_thk_mm,
                        "bolt_hole_mm": d.bolt_hole_mm,
                    }))
                }
                "saddle" => {
                    let d = saddle_standard_dims(dn, model);
                    Ok(json!({
                        "ok": true,
                        "kind": "support_pad",
                        "standard": "NB/T 47065.1-2018",
                        "support_type": "saddle",
                        "model": model,
                        "dn_mm": dn,
                        "wear_width_mm": d.wear_width_mm,
                        "wear_thk_mm": d.wear_thk_mm,
                        "base_width_mm": d.base_width_mm,
                        "base_length_mm": d.saddle_width_mm,
                        "base_thk_mm": d.base_thk_mm,
                        "bolt_pitch_mm": d.bolt_pitch_mm,
                    }))
                }
                _ => Err(crate::error::invalid(
                    "support_type",
                    format!("不支持的支座垫板类型 {stype}（支持 ear_lug / leg / bracket / saddle）"),
                )),
            }
        }
        other => Err(crate::error::invalid(
            "kind",
            format!("不支持的查询类型 {other}（支持 flange / vessel_gasket / pipe_gasket / head / repad / sight_glass / structural_steel / tee / reducer / pipe_cap / spectacle_blind / support_pad / hx_tube / elbow / safety_valve / rupture_disc / breather_arrestor / material / rigid_ring / handhole / ax_lug / pwht / skirt_chair / groove）"),
        )),
    }
}

#[cfg(test)]
mod lookup_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn catalog_lookup_covers_hx_elbow_safety_and_material() {
        let hx = lookup(&json!({
            "kind": "hx_tube",
            "tube_od_mm": 25,
            "shell_dn_mm": 1200,
            "unsupported_span_mm": 600,
            "grade": "I"
        }))
        .unwrap();
        assert_eq!(hx["min_pitch_mm"], 32.0);
        assert_eq!(hx["u_bend_min_radius_mm"], 50.0);
        assert_eq!(hx["baffle_min_thickness_mm"], 8.0);

        let el = lookup(&json!({ "kind": "elbow", "dn": 100, "radius_kind": "LR" })).unwrap();
        assert_eq!(el["bend_radius_mm"], 152.0);

        let sv = lookup(&json!({ "kind": "safety_valve", "dn": 50, "pn_bar": 16 })).unwrap();
        assert_eq!(sv["record"]["outlet_dn_mm"], 80);

        let mat = lookup(&json!({ "kind": "material", "grade": "Q345R+PTFE" })).unwrap();
        assert_eq!(mat["lining"]["density_kg_m3"], 2180.0);
        assert_eq!(mat["vent_hole_boss"]["vent_hole_allowed"], true);

        let vg = lookup(&json!({
            "kind": "vessel_gasket",
            "gasket_type": "metal_jacketed",
            "pressure_mpa": 1.6,
            "dn": 1000
        }))
        .unwrap();
        assert_eq!(vg["standard"], "NB/T 47026-2012");
    }

    #[test]
    fn flange_audit_bounds_and_high_pressure_hub_verified() {
        // NB/T 47021 超 1.6 MPa 拒绝；PN0.25 命中
        assert!(vessel_flange_dims("NB/T 47021-2012", 2.5, 500.0).is_none());
        assert!(vessel_flange_dims("NB/T 47021-2012", 0.25, 1000.0).is_some());

        // NB/T 47022 超 2.5 MPa 拒绝
        assert!(vessel_flange_dims("NB/T 47022-2012", 4.0, 800.0).is_none());

        // NB/T 47023 DN1000 的 PN1.0 与 PN1.6 同为 56 mm（标准表值），此后逐级递增。
        let t10 = vessel_flange_dims("NB/T 47023-2012", 1.0, 1000.0)
            .unwrap()
            .thickness_mm;
        let t16 = vessel_flange_dims("NB/T 47023-2012", 1.6, 1000.0)
            .unwrap()
            .thickness_mm;
        let t25 = vessel_flange_dims("NB/T 47023-2012", 2.5, 1000.0)
            .unwrap()
            .thickness_mm;
        let t40 = vessel_flange_dims("NB/T 47023-2012", 4.0, 1000.0)
            .unwrap()
            .thickness_mm;
        let t64 = vessel_flange_dims("NB/T 47023-2012", 6.4, 1000.0)
            .unwrap()
            .thickness_mm;
        assert!(t10 <= t16 && t16 < t25 && t25 < t40 && t40 < t64);

        // 管法兰型式与压力等级合规校验
        assert!(validate_pipe_flange_combo("HG/T 20592-2009", "PL", "PN100", 100.0).is_err());
        assert!(validate_pipe_flange_combo("HG/T 20615-2009", "SO", "Class 900", 100.0).is_err());
        assert!(validate_pipe_flange_combo("HG/T 20592-2009", "WN", "PN160", 500.0).is_err());
        assert!(validate_pipe_flange_combo("HG/T 20592-2009", "WN", "PN100", 200.0).is_ok());

        // 高压管法兰颈高应明显高于 PN16 / Class 150
        let pn16 = flange_dims("HG/T 20592-2009", "PN16", 100.0, 114.3);
        let pn160 = flange_dims("HG/T 20592-2009", "PN160", 100.0, 114.3);
        assert!(pn160.hub_height_mm > pn16.hub_height_mm);

        // NB/T 47023 PN0.6~2.5 的直径上限为 DN2600；DN3000 不属于该标准系列，不得外推。
        assert_eq!(
            vessel_flange_dims("NB/T 47023-2012", 1.6, 2600.0)
                .unwrap()
                .od_mm,
            2875.0
        );
        assert!(vessel_flange_dims("NB/T 47023-2012", 1.6, 3000.0).is_none());
        // NB/T 47022 乙型平焊为有限档位系列（档位以实现表为准），
        // 系列内命中即可，未收录档位（如 DN2600@PN1.0）应返回 None 而非外推值
        assert!(vessel_flange_dims("NB/T 47022-2012", 1.0, 1500.0).is_some());
        assert!(vessel_flange_dims("NB/T 47022-2012", 1.0, 2600.0).is_none());
        let b47 = flange_dims("GB/T 9124.2-2019", "Class 300", 800.0, 813.0);
        assert_eq!(b47.od_mm, 1149.0);
        assert_eq!(b47.bolt_count, 28);
        let pl = flange_dims_by_type("HG/T 20592-2009", "PL", "PN16", 300.0, 323.9);
        let so = flange_dims_by_type("HG/T 20592-2009", "SO", "PN16", 300.0, 323.9);
        let wn = flange_dims_by_type("HG/T 20592-2009", "WN", "PN16", 300.0, 323.9);
        assert_eq!(pl.hub_height_mm, 0.0);
        assert!(so.hub_height_mm > 0.0 && so.hub_height_mm < wn.hub_height_mm);
        assert!(validate_pipe_flange_combo("HG/T 20592-2009", "SW", "PN40", 100.0).is_err());
        assert!(validate_pipe_flange_combo("HG/T 20592-2009", "SW", "PN40", 50.0).is_ok());
    }

    #[test]
    fn vcad_flange_tables_cover_all_types_and_large_diameters() {
        let pl300 = flange_dims_by_type("HG/T 20592-2009", "PL", "PN16", 300.0, 323.9);
        let so300 = flange_dims_by_type("HG/T 20592-2009", "SO", "PN16", 300.0, 323.9);
        let wn300 = flange_dims_by_type("HG/T 20592-2009", "WN", "PN16", 300.0, 323.9);
        assert_eq!((pl300.thickness_mm, pl300.hub_height_mm), (32.0, 0.0));
        assert_eq!((so300.thickness_mm, so300.hub_height_mm, so300.hub_od_mm), (28.0, 18.0, 350.0));
        assert_eq!((wn300.thickness_mm, wn300.hub_height_mm, wn300.hub_od_mm), (28.0, 50.0, 344.0));

        let pl_pn6 = flange_dims_by_type("HG/T 20592-2009", "PL", "PN6", 100.0, 114.3);
        let so_pn6 = flange_dims_by_type("HG/T 20592-2009", "SO", "PN6", 100.0, 114.3);
        assert_eq!((pl_pn6.thickness_mm, pl_pn6.hub_height_mm), (18.0, 0.0));
        assert_eq!((so_pn6.thickness_mm, so_pn6.hub_height_mm), (16.0, 24.0));

        let lwn = flange_dims_by_type("HG/T 20615-2009", "LWN", "Class 300", 100.0, 114.3);
        assert_eq!(lwn.od_mm, 255.0);
        assert!(lwn.hub_height_mm > 150.0);
        let bl = flange_dims_by_type("HG/T 20615-2009", "BL", "Class 300", 100.0, 114.3);
        assert_eq!((bl.od_mm, bl.hub_height_mm), (255.0, 0.0));

        let f20623b = flange_dims("HG/T 20623B-2009", "Class 150", 650.0, 660.4);
        assert_eq!((f20623b.od_mm, f20623b.bolt_count), (785.0, 36));
        let dn2000 = flange_dims("HG/T 20592-2009", "PN16", 2000.0, 2020.0);
        assert_eq!((dn2000.od_mm, dn2000.bolt_count), (2345.0, 48));
    }

    #[test]
    fn saddle_and_manhole_audit_fixes() {
        // 1) TABLE_B 与 VcAD 11 处差异对齐 + clearance_h_mm + 小直径筋板覆盖 DN168~950
        let bi1000 = saddle_standard_dims(1000.0, "BI");
        assert_eq!((bi1000.wear_width_mm, bi1000.clearance_h_mm), (330.0, 200.0));
        let bi1600 = saddle_standard_dims(1600.0, "BI");
        assert_eq!((bi1600.wear_width_mm, bi1600.clearance_h_mm), (440.0, 250.0));
        let bi4000 = saddle_standard_dims(4000.0, "BI");
        assert_eq!((bi4000.base_width_mm, bi4000.bolt_pitch_mm), (2940.0, 2660.0));
        let sm600 = saddle_standard_dims(600.0, "BI");
        assert_eq!((sm600.rib_len_mm, sm600.rib_bottom_width_mm), (300.0, 150.0));
        let sm950 = saddle_standard_dims(950.0, "BI");
        assert_eq!((sm950.rib_len_mm, sm950.rib_bottom_width_mm), (470.0, 170.0));

        // 2) 鞍座载荷表越界返回 None
        assert!(crate::standards::data::vcad_saddle_data::lookup_saddle_load("A", 4000.0).is_none());
        assert!(crate::standards::data::vcad_saddle_data::lookup_saddle_load("BI", 5000.0).is_none());
        assert!(crate::standards::data::vcad_saddle_data::lookup_saddle_load("BI", 168.0).is_none());
        assert!(crate::standards::data::vcad_saddle_data::lookup_saddle_load("BI", 1600.0).is_some());

        // 3) HG/T 21515 常压人孔严格按表 2.0.3（DN500: b=14, b1=10, M16×50, s=6, H1=160, H2=90）
        let m21515 = manhole_dims("HG/T 21515-2014", 500.0, "常压");
        let m21516 = manhole_dims("HG/T 21516-2014", 500.0, "PN6");
        assert_eq!((m21515.flange_thk_mm, m21515.cover_thk_mm, m21515.bolt_dia_mm), (14.0, 10.0, 16.0));
        assert!(m21515.flange_thk_mm < m21516.flange_thk_mm);
        assert_eq!(manhole_std_neck("HG/T 21515-2014", 500.0, "常压"), Some((6.0, 160.0, 90.0)));

        // 4) NB/T 47021-2012 按压力等级动态查容器法兰表
        let m47021_p6 = manhole_dims("NB/T 47021-2012", 500.0, "PN6");
        let m47021_p16 = manhole_dims("NB/T 47021-2012", 500.0, "PN16");
        assert!(m47021_p16.flange_thk_mm >= m47021_p6.flange_thk_mm);
        assert!(m47021_p16.bolt_count >= m47021_p6.bolt_count);

        // 5) 13 项人孔标准核定：回转/垂直吊盖/水平吊盖、SO 锥颈、21526/21527 无 RF
        let m21519 = manhole_dims("HG/T 21519-2014", 500.0, "PN6");
        let m21522 = manhole_dims("HG/T 21522-2014", 500.0, "PN6");
        assert!(m21519.is_davit_hang && m21522.is_davit_hang);
        assert_eq!((m21519.hinge_a_mm, m21519.davit_h3_mm, m21519.handle_b_mm), (375.0, 493.0, 300.0));
        assert_eq!((m21522.hinge_a_mm, m21522.davit_h3_mm, m21522.handle_b_mm), (370.0, 194.0, 0.0));
        assert_eq!(manhole_std_neck("HG/T 21522-2014", 500.0, "PN6"), Some((6.0, 295.0, 194.0)));

        let m21517_p10 = manhole_dims("HG/T 21517-2014", 500.0, "PN10");
        let m21517_p16 = manhole_dims("HG/T 21517-2014", 500.0, "PN16");
        assert_eq!((m21517_p10.flange_od_mm, m21517_p10.flange_thk_mm, m21517_p10.cover_thk_mm), (670.0, 28.0, 26.0));
        assert_eq!((m21517_p16.flange_od_mm, m21517_p16.flange_thk_mm, m21517_p16.cover_thk_mm), (715.0, 44.0, 42.0));
        assert!(manhole_hub_dims("HG/T 21517-2014", 500.0, "PN16", 530.0).is_some());
        assert!(manhole_hub_dims("HG/T 21520-2014", 500.0, "PN16", 530.0).is_some());

        let m21518_p63 = manhole_dims("HG/T 21518-2014", 400.0, "PN63");
        assert_eq!((m21518_p63.flange_od_mm, m21518_p63.bolt_dia_mm, m21518_p63.bolt_count), (670.0, 39.0, 16));
        let m21521 = manhole_dims("HG/T 21521-2014", 500.0, "PN25");
        let m21524 = manhole_dims("HG/T 21524-2014", 500.0, "PN25");
        assert_eq!((m21521.hinge_a_mm, m21521.davit_h3_mm), (420.0, 535.0));
        assert_eq!((m21524.hinge_a_mm, m21524.davit_h3_mm, m21524.handle_b_mm), (415.0, 218.0, 0.0));

        assert!(manhole_rf_dims("HG/T 21526-2014", 450.0, "PN6").is_none());
        assert!(manhole_rf_dims("HG/T 21527-2014", 500.0, "PN6").is_none());
        let m21525 = manhole_dims("HG/T 21525-2014", 500.0, "常压");
        assert_eq!((m21525.hinge_a_mm, m21525.hinge_span_l_mm, m21525.handle_b_mm, m21525.davit_h3_mm), (320.0, 710.0, 660.0, 354.0));
    }

    #[test]
    fn catalog_lookup_structural_steel_by_designation_and_family() {
        let by_desig = lookup(&json!({
            "kind": "structural_steel",
            "designation": "[14a"
        }))
        .unwrap();
        assert_eq!(by_desig["ok"], true);
        assert_eq!(by_desig["record"]["designation"], "[14a");

        let by_family = lookup(&json!({
            "kind": "structural_steel",
            "family": "HBEAM"
        }))
        .unwrap();
        assert_eq!(by_family["ok"], true);
        assert_eq!(by_family["family"], "HBEAM");
        assert!(by_family["count"].as_u64().unwrap_or(0) > 0);

        let err = lookup(&json!({ "kind": "structural_steel" }));
        assert!(err.is_err());
    }
}
