//! 钢制对焊管件（三通/异径管/管帽）、8字盲板与热轧型钢 1:1 三维参数化建模器：
//! - `tee`：GB/T 12459-2025 表 8 钢制对焊等径三通（主管 C + 支管 M 真实内孔贯通）
//! - `reducer`：GB/T 12459-2025 表 10 同心异径管（大小头，锥台内外壁贯通）
//! - `pipe_cap`：GB/T 12459-2025 表 11 钢制对焊管帽（支持常规 E 与厚壁 E1 自动切换 + 内腔掏空）
//! - `spectacle_blind`：HG/T 21547-2016 8字盲板（实心盲板端 + 垫环通孔端 + 连接筋板单连通实体）
//! - `steel_beam`：GB/T 706-2026 / GB/T 11263-2024 热轧槽钢/工字钢/等边角钢/H型钢真实断面拉伸实体

use super::safety::default_elbow_wall_mm;
use super::AccessoryCtx;
use crate::catalog;
use crate::core::cad_ops::create_component;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::store::cmd;
use serde_json::{json, Map, Value};
use std::f64::consts::PI;

fn offset_pt(base: [f64; 3], dir: [f64; 3], dist: f64) -> [f64; 3] {
    [
        base[0] + dir[0] * dist,
        base[1] + dir[1] * dist,
        base[2] + dir[2] * dist,
    ]
}

/// 钢制对焊等径三通物理净重估算（kg）。
pub(crate) fn tee_mass_kg(pipe_od_mm: f64, wall_mm: f64, c_mm: f64, m_mm: f64, rho_kg_m3: f64) -> f64 {
    let r_o = pipe_od_mm * 0.5;
    let r_i = (r_o - wall_mm).max(0.0);
    let eff_len = (2.0 * c_mm + m_mm - r_o).max(c_mm);
    let vol_mm3 = PI * (r_o * r_o - r_i * r_i).max(0.0) * eff_len;
    (vol_mm3 * 1e-9 * rho_kg_m3 * 100.0).round() / 100.0
}

/// 钢制对焊异径管物理净重估算（kg）。
pub(crate) fn reducer_mass_kg(
    large_od_mm: f64,
    small_od_mm: f64,
    wall_mm: f64,
    h_mm: f64,
    rho_kg_m3: f64,
) -> f64 {
    let r1_o = large_od_mm * 0.5;
    let r2_o = small_od_mm * 0.5;
    let r1_i = (r1_o - wall_mm).max(0.0);
    let r2_i = (r2_o - wall_mm).max(0.0);
    let v_out = (PI * h_mm / 3.0) * (r1_o * r1_o + r1_o * r2_o + r2_o * r2_o);
    let v_in = (PI * h_mm / 3.0) * (r1_i * r1_i + r1_i * r2_i + r2_i * r2_i);
    ((v_out - v_in).max(0.0) * 1e-9 * rho_kg_m3 * 100.0).round() / 100.0
}

/// 钢制对焊管帽物理净重估算（kg）。
pub(crate) fn pipe_cap_mass_kg(pipe_od_mm: f64, wall_mm: f64, e_mm: f64, rho_kg_m3: f64) -> f64 {
    let r_o = pipe_od_mm * 0.5;
    let r_i = (r_o - wall_mm).max(0.0);
    // 近似为直边段 + 2:1 椭圆封头体积
    let h_dome = (r_o * 0.5).min(e_mm * 0.75);
    let h_str = (e_mm - h_dome).max(0.0);
    let v_out = PI * r_o * r_o * h_str + (2.0 / 3.0) * PI * r_o * r_o * h_dome;
    let h_dome_i = (h_dome - wall_mm).max(0.0);
    let v_in = PI * r_i * r_i * h_str + (2.0 / 3.0) * PI * r_i * r_i * h_dome_i;
    ((v_out - v_in).max(0.0) * 1e-9 * rho_kg_m3 * 100.0).round() / 100.0
}

/// GB/T 12459-2025 表 8 钢制对焊等径三通 1:1 实体：
/// 支管沿 `d` 自 `mount_base` 伸出 `C`，主管沿 `u` 居中跨越 `[-C, +C]`，非预览模式下贯通内外流道。
pub(super) fn build_tee(
    ctx: &AccessoryCtx<'_>,
    params: &mut Map<String, Value>,
) -> Result<(String, String, String), PluginError> {
    let input = ctx.input;
    let dn = input.dn.unwrap_or(100.0).round().max(1.0) as u32;
    let spec = catalog::find_tee(dn).ok_or_else(|| {
        invalid(
            "dn",
            format!("GB/T 12459-2025 未找到 DN{dn} 等径三通（支持 DN15~DN1200）"),
        )
    })?;
    let series = input
        .pipe_series
        .as_deref()
        .unwrap_or("A")
        .trim()
        .to_ascii_uppercase();
    let pipe_od = if series == "B" && spec.od_series_ii_mm > 0.0 {
        spec.od_series_ii_mm
    } else {
        spec.od_series_i_mm
    };
    let wall_t = input
        .wall_thickness_mm
        .unwrap_or_else(|| default_elbow_wall_mm(spec.dn_mm))
        .clamp(1.5, (pipe_od * 0.4).max(2.0));
    let r_o = pipe_od * 0.5;
    let r_i = (r_o - wall_t).max(2.0);
    let c_len = spec.center_to_end_c_mm;
    let m_len = spec.branch_to_end_m_mm;

    control::progress(
        0.2,
        &format!("创建等径三通 {}：GB/T 12459-2025 DN{} C={c_len:.0} M={m_len:.0}", ctx.id, spec.dn_mm),
    );
    let (_cid, cname, bname) = create_component(&format!("TEE_DN{}", spec.dn_mm))?;

    // 1) 支管（沿 d 从 mount_base 至中心点，长 M）
    cmd(
        "solid.cylinder",
        json!({
            "radius": r_o,
            "height": m_len,
            "base": ctx.mount_base,
            "axis": ctx.d,
            "operation": "new",
            "body_name": bname,
        }),
    )?;

    // 2) 主管（沿 u 居中于 center = mount_base + d * M，全长 2C）
    let center = offset_pt(ctx.mount_base, ctx.d, m_len);
    let run_start = offset_pt(center, ctx.u, -c_len);
    let run_body = format!("{bname}_run");
    cmd(
        "solid.cylinder",
        json!({
            "radius": r_o,
            "height": 2.0 * c_len,
            "base": run_start,
            "axis": ctx.u,
            "operation": "new",
            "body_name": run_body,
        }),
    )?;
    cmd(
        "solid.combine",
        json!({
            "target": bname,
            "tools": [run_body],
            "operation": "join",
            "keep_tools": false,
        }),
    )?;

    if !ctx.preview {
        // 贯通主管与支管内孔
        cmd(
            "solid.cylinder",
            json!({
                "radius": r_i,
                "height": 2.0 * c_len + 6.0,
                "base": offset_pt(center, ctx.u, -(c_len + 3.0)),
                "axis": ctx.u,
                "operation": "cut",
                "targets": [bname],
            }),
        )?;
        cmd(
            "solid.cylinder",
            json!({
                "radius": r_i,
                "height": m_len + 4.0,
                "base": offset_pt(ctx.mount_base, ctx.d, -2.0),
                "axis": ctx.d,
                "operation": "cut",
                "targets": [bname],
            }),
        )?;
    }

    let grade = params
        .get("material")
        .and_then(|v| v.as_str())
        .unwrap_or("Q345R");
    let mass_kg = tee_mass_kg(pipe_od, wall_t, c_len, m_len, catalog::density_kg_m3(grade));
    params.insert("standard".into(), json!(spec.standard));
    params.insert("dn".into(), json!(spec.dn_mm));
    params.insert("pipe_series".into(), json!(series));
    params.insert("pipe_od_mm".into(), json!(pipe_od));
    params.insert("wall_thickness_mm".into(), json!(wall_t));
    params.insert("center_to_end_c_mm".into(), json!(c_len));
    params.insert("branch_to_end_m_mm".into(), json!(m_len));
    params.insert("mass_kg".into(), json!(mass_kg));
    Ok((
        cname,
        bname,
        format!("{} T DN{} Φ{pipe_od:.1}×{wall_t:.1} C={c_len:.0}", spec.standard, spec.dn_mm),
    ))
}

/// GB/T 12459-2025 表 10 钢制对焊同心异径管（大小头）1:1 实体：
/// 沿 `d` 自大端外径 `large_od` 过渡至小端外径 `small_od`（全长 `H`），非预览模式下切除内锥流道。
pub(super) fn build_reducer(
    ctx: &AccessoryCtx<'_>,
    params: &mut Map<String, Value>,
) -> Result<(String, String, String), PluginError> {
    let input = ctx.input;
    let large_dn = input.dn.unwrap_or(150.0).round().max(1.0) as u32;
    let small_dn = input
        .small_dn
        .unwrap_or_else(|| if large_dn >= 150 { 100.0 } else { 50.0 })
        .round()
        .max(1.0) as u32;
    let spec = catalog::find_reducer(large_dn, small_dn).ok_or_else(|| {
        invalid(
            "small_dn",
            format!("GB/T 12459-2025 未找到 DN{large_dn}×DN{small_dn} 异径管标准规格"),
        )
    })?;
    let wall_t = input
        .wall_thickness_mm
        .unwrap_or_else(|| default_elbow_wall_mm(spec.large_dn_mm))
        .clamp(1.5, (spec.small_od_i_mm * 0.4).max(2.0));
    let r1_o = spec.large_od_i_mm * 0.5;
    let r2_o = spec.small_od_i_mm * 0.5;
    let r1_i = (r1_o - wall_t).max(2.0);
    let r2_i = (r2_o - wall_t).max(2.0);
    let h_len = spec.length_h_mm;

    control::progress(
        0.2,
        &format!(
            "创建同心异径管 {}：GB/T 12459-2025 DN{}×DN{} H={h_len:.0}",
            ctx.id, spec.large_dn_mm, spec.small_dn_mm
        ),
    );
    let (_cid, cname, bname) =
        create_component(&format!("REDUCER_DN{}x{}", spec.large_dn_mm, spec.small_dn_mm))?;

    cmd(
        "solid.cone",
        json!({
            "radius": r1_o,
            "top_radius": r2_o,
            "height": h_len,
            "base": ctx.mount_base,
            "axis": ctx.d,
            "operation": "new",
            "body_name": bname,
        }),
    )?;

    if !ctx.preview {
        cmd(
            "solid.cone",
            json!({
                "radius": r1_i,
                "top_radius": r2_i,
                "height": h_len + 4.0,
                "base": offset_pt(ctx.mount_base, ctx.d, -2.0),
                "axis": ctx.d,
                "operation": "cut",
                "targets": [bname],
            }),
        )?;
    }

    let grade = params
        .get("material")
        .and_then(|v| v.as_str())
        .unwrap_or("Q345R");
    let mass_kg = reducer_mass_kg(
        spec.large_od_i_mm,
        spec.small_od_i_mm,
        wall_t,
        h_len,
        catalog::density_kg_m3(grade),
    );
    params.insert("standard".into(), json!(spec.standard));
    params.insert("dn".into(), json!(spec.large_dn_mm));
    params.insert("small_dn".into(), json!(spec.small_dn_mm));
    params.insert("large_od_mm".into(), json!(spec.large_od_i_mm));
    params.insert("small_od_mm".into(), json!(spec.small_od_i_mm));
    params.insert("wall_thickness_mm".into(), json!(wall_t));
    params.insert("length_h_mm".into(), json!(h_len));
    params.insert("mass_kg".into(), json!(mass_kg));
    Ok((
        cname,
        bname,
        format!(
            "{} R(C) DN{}×DN{} H={h_len:.0} δ={wall_t:.1}",
            spec.standard, spec.large_dn_mm, spec.small_dn_mm
        ),
    ))
}

/// GB/T 12459-2025 表 11 钢制对焊管帽 1:1 实体：
/// 直边段 + 两段圆滑过渡封头帽体（常规壁厚取 `E`，超过极限壁厚自动切换 `E1`），非预览模式下保留顶壁厚掏空内腔。
pub(super) fn build_pipe_cap(
    ctx: &AccessoryCtx<'_>,
    params: &mut Map<String, Value>,
) -> Result<(String, String, String), PluginError> {
    let input = ctx.input;
    let dn = input.dn.unwrap_or(100.0).round().max(1.0) as u32;
    let spec = catalog::find_pipe_cap(dn).ok_or_else(|| {
        invalid(
            "dn",
            format!("GB/T 12459-2025 未找到 DN{dn} 对焊管帽（支持 DN15~DN1200）"),
        )
    })?;
    let series = input
        .pipe_series
        .as_deref()
        .unwrap_or("A")
        .trim()
        .to_ascii_uppercase();
    let pipe_od = if series == "B" && spec.od_series_ii_mm > 0.0 {
        spec.od_series_ii_mm
    } else {
        spec.od_series_i_mm
    };
    let wall_t = input
        .wall_thickness_mm
        .unwrap_or_else(|| default_elbow_wall_mm(spec.dn_mm))
        .clamp(1.5, (pipe_od * 0.4).max(2.0));
    let r_o = pipe_od * 0.5;
    let r_i = (r_o - wall_t).max(2.0);
    let e_len = if spec.limit_thickness_mm > 0.0 && wall_t > spec.limit_thickness_mm {
        spec.thick_length_e1_mm
    } else {
        spec.length_e_mm
    };
    let h_dome = (r_o * 0.5).min(e_len * 0.72).max(6.0);
    let h_str = (e_len - h_dome).max(4.0);
    let h_d1 = h_dome * 0.58;
    let h_d2 = (h_dome - h_d1).max(2.0);

    control::progress(
        0.2,
        &format!("创建对焊管帽 {}：GB/T 12459-2025 DN{} E={e_len:.0}", ctx.id, spec.dn_mm),
    );
    let (_cid, cname, bname) = create_component(&format!("PIPE_CAP_DN{}", spec.dn_mm))?;

    cmd(
        "solid.cylinder",
        json!({
            "radius": r_o,
            "height": h_str + 0.5,
            "base": ctx.mount_base,
            "axis": ctx.d,
            "operation": "new",
            "body_name": bname,
        }),
    )?;
    let d1 = format!("{bname}_d1");
    cmd(
        "solid.cone",
        json!({
            "radius": r_o,
            "top_radius": r_o * 0.68,
            "height": h_d1 + 0.5,
            "base": offset_pt(ctx.mount_base, ctx.d, h_str),
            "axis": ctx.d,
            "operation": "new",
            "body_name": d1,
        }),
    )?;
    let d2 = format!("{bname}_d2");
    cmd(
        "solid.cone",
        json!({
            "radius": r_o * 0.68,
            "top_radius": r_o * 0.16,
            "height": h_d2,
            "base": offset_pt(ctx.mount_base, ctx.d, h_str + h_d1),
            "axis": ctx.d,
            "operation": "new",
            "body_name": d2,
        }),
    )?;
    cmd(
        "solid.combine",
        json!({
            "target": bname,
            "tools": [d1, d2],
            "operation": "join",
            "keep_tools": false,
        }),
    )?;

    if !ctx.preview && e_len > wall_t + 6.0 {
        let cavity_h = (e_len - wall_t - 2.0).max(4.0);
        cmd(
            "solid.cylinder",
            json!({
                "radius": r_i,
                "height": cavity_h + 2.0,
                "base": offset_pt(ctx.mount_base, ctx.d, -2.0),
                "axis": ctx.d,
                "operation": "cut",
                "targets": [bname],
            }),
        )?;
    }

    let grade = params
        .get("material")
        .and_then(|v| v.as_str())
        .unwrap_or("Q345R");
    let mass_kg = pipe_cap_mass_kg(pipe_od, wall_t, e_len, catalog::density_kg_m3(grade));
    params.insert("standard".into(), json!(spec.standard));
    params.insert("dn".into(), json!(spec.dn_mm));
    params.insert("pipe_series".into(), json!(series));
    params.insert("pipe_od_mm".into(), json!(pipe_od));
    params.insert("wall_thickness_mm".into(), json!(wall_t));
    params.insert("length_e_mm".into(), json!(e_len));
    params.insert("mass_kg".into(), json!(mass_kg));
    Ok((
        cname,
        bname,
        format!("{} CAP DN{} Φ{pipe_od:.1}×{wall_t:.1} E={e_len:.0}", spec.standard, spec.dn_mm),
    ))
}

/// HG/T 21547-2016 管道用钢制 8 字盲板（RF 突面型）1:1 实体：
/// 实心盲板端（外径 D，厚 t）+ 中心距 A 的环形垫环端（外径 D，内径 B，厚 t）+ 连接筋板（宽 W，厚 t）合并为单连通实体。
pub(super) fn build_spectacle_blind(
    ctx: &AccessoryCtx<'_>,
    params: &mut Map<String, Value>,
) -> Result<(String, String, String), PluginError> {
    let input = ctx.input;
    let dn = input.dn.unwrap_or(100.0).round().max(1.0) as u32;
    let pn = input.pn_bar.unwrap_or(16);
    let spec = catalog::find_spectacle_blind(dn, pn).ok_or_else(|| {
        invalid(
            "dn",
            format!("HG/T 21547-2016 未找到 DN{dn} PN{pn} 8字盲板（PN16 覆盖 DN15~600，PN40 覆盖 DN15~400）"),
        )
    })?;

    control::progress(
        0.2,
        &format!(
            "创建 8 字盲板 {}：{} DN{} PN{} t={:.0}",
            ctx.id, spec.standard, spec.dn_mm, spec.pn_bar, spec.thickness_t_mm
        ),
    );
    let (cid, cname, bname) =
        create_component(&format!("SPEC_BLIND_DN{}_PN{}", spec.dn_mm, spec.pn_bar))?;

    let r_out = spec.outer_d_mm * 0.5;
    let r_in = spec.inner_d_mm * 0.5;
    let dist_a = spec.center_dist_a_mm;
    let thk = spec.thickness_t_mm;
    let half_w = (spec.web_width_mm * 0.5).min(r_out * 0.72);

    // 1) 实心盲板圆盘（坐落于 mount_base）
    cmd(
        "solid.cylinder",
        json!({
            "radius": r_out,
            "height": thk,
            "base": ctx.mount_base,
            "axis": ctx.d,
            "operation": "new",
            "body_name": bname,
        }),
    )?;

    // 2) 垫环端圆盘（沿 u 偏移中心距 A）
    let spacer_center = offset_pt(ctx.mount_base, ctx.u, dist_a);
    let spacer_body = format!("{bname}_ring");
    cmd(
        "solid.cylinder",
        json!({
            "radius": r_out,
            "height": thk,
            "base": spacer_center,
            "axis": ctx.d,
            "operation": "new",
            "body_name": spacer_body,
        }),
    )?;

    // 3) 中间连接筋板（沿局部平面 {origin: mount_base, x_dir: u, y_dir: v} 拉伸厚度 t，两端嵌入圆盘保证单连通）
    let x0 = (r_out * 0.55).min(dist_a * 0.35);
    let x1 = (dist_a - x0).max(x0 + 8.0);
    let sk_web = format!("Sk_SpecWeb_{cid}");
    cmd(
        "sketch.create",
        json!({
            "plane": {
                "origin": ctx.mount_base,
                "x_dir": ctx.u,
                "y_dir": ctx.v,
            },
            "name": sk_web,
        }),
    )?;
    cmd(
        "sketch.line",
        json!({
            "points": [[x0, -half_w], [x1, -half_w], [x1, half_w], [x0, half_w]],
            "closed": true,
        }),
    )?;
    let web_body = format!("{bname}_web");
    cmd(
        "solid.extrude",
        json!({
            "sketch": sk_web,
            "distance": thk,
            "direction": "positive",
            "operation": "new",
            "body_name": web_body,
        }),
    )?;

    cmd(
        "solid.combine",
        json!({
            "target": bname,
            "tools": [spacer_body, web_body],
            "operation": "join",
            "keep_tools": false,
        }),
    )?;

    // 4) 切出垫环通孔（直径 B）及连接板定位吊孔（W ≥ 50 时开 Φ16 孔）
    cmd(
        "solid.cylinder",
        json!({
            "radius": r_in,
            "height": thk + 4.0,
            "base": offset_pt(spacer_center, ctx.d, -2.0),
            "axis": ctx.d,
            "operation": "cut",
            "targets": [bname],
        }),
    )?;
    if !ctx.preview && spec.web_width_mm >= 50.0 {
        let mid_web = offset_pt(ctx.mount_base, ctx.u, dist_a * 0.5);
        cmd(
            "solid.cylinder",
            json!({
                "radius": 8.0,
                "height": thk + 4.0,
                "base": offset_pt(mid_web, ctx.d, -2.0),
                "axis": ctx.d,
                "operation": "cut",
                "targets": [bname],
            }),
        )?;
    }

    params.insert("standard".into(), json!(spec.standard));
    params.insert("dn".into(), json!(spec.dn_mm));
    params.insert("pn_bar".into(), json!(spec.pn_bar));
    params.insert("outer_d_mm".into(), json!(spec.outer_d_mm));
    params.insert("inner_d_mm".into(), json!(spec.inner_d_mm));
    params.insert("center_dist_a_mm".into(), json!(spec.center_dist_a_mm));
    params.insert("thickness_t_mm".into(), json!(spec.thickness_t_mm));
    params.insert("mass_kg".into(), json!(spec.unit_weight_kg));
    Ok((
        cname,
        bname,
        format!(
            "{} 8字盲板 DN{} PN{} Ø{:.0}×t{:.0} A={:.0}",
            spec.standard, spec.dn_mm, spec.pn_bar, spec.outer_d_mm, spec.thickness_t_mm, spec.center_dist_a_mm
        ),
    ))
}

pub(crate) fn steel_category_cn(category: &str) -> &'static str {
    match category {
        "CHANNEL" | "槽钢" => "槽钢",
        "IBEAM" | "工字钢" => "工字钢",
        "ANGLE" | "等边角钢" => "等边角钢",
        "HBEAM" | "H型钢" => "H型钢",
        _ => "型钢",
    }
}

/// 生成热轧型钢 1:1 真实二维截面多边形（槽钢 C 形 / 工字钢与 H 型钢 I-H 形 / 等边角钢 L 形）。
pub(crate) fn structural_steel_section_points(spec: &catalog::StructuralSteelSpec) -> Vec<[f64; 2]> {
    let h = spec.height_h_mm;
    let b = spec.width_b_mm;
    let d = spec.web_thk_d_mm;
    let t = spec.flange_thk_t_mm;
    match spec.category {
        "CHANNEL" | "槽钢" => {
            // 背板紧贴 x=0，翼缘沿 +x 伸出 b，截面高沿 y ∈ [-h/2, +h/2]
            let hh = h * 0.5;
            vec![
                [0.0, -hh],
                [b, -hh],
                [b, -hh + t],
                [d, -hh + t],
                [d, hh - t],
                [b, hh - t],
                [b, hh],
                [0.0, hh],
            ]
        }
        "ANGLE" | "等边角钢" => {
            // L 形截面：两肢分别沿 +x (0..b) 与 +y (0..h)，肢厚 d
            vec![
                [0.0, 0.0],
                [b, 0.0],
                [b, d],
                [d, d],
                [d, h],
                [0.0, h],
            ]
        }
        _ => {
            // 工字钢 / H型钢：对称 I/H 截面，高度沿 +x ∈ [0, h]，翼缘宽沿 y ∈ [-b/2, +b/2]
            let hb = b * 0.5;
            let hd = d * 0.5;
            vec![
                [0.0, -hb],
                [t, -hb],
                [t, -hd],
                [h - t, -hd],
                [h - t, -hb],
                [h, -hb],
                [h, hb],
                [h - t, hb],
                [h - t, hd],
                [t, hd],
                [t, hb],
                [0.0, hb],
            ]
        }
    }
}

/// GB/T 706-2016 / GB/T 11263-2017 热轧型钢（槽钢/工字钢/等边角钢/H型钢）1:1 真实断面拉伸实体：
/// 截面建立在局部平面 `{origin: mount_base, x_dir: d, y_dir: v}`，沿切向 `u` 对称拉伸 `beam_length_mm`。
pub(super) fn build_steel_beam(
    ctx: &AccessoryCtx<'_>,
    params: &mut Map<String, Value>,
) -> Result<(String, String, String), PluginError> {
    let input = ctx.input;
    let desig = input
        .steel_designation
        .as_deref()
        .unwrap_or("[10")
        .trim();
    let spec = catalog::find_structural_steel(desig).ok_or_else(|| {
        invalid(
            "steel_designation",
            format!("未找到热轧型钢型号 {desig}（支持 GB/T 706 槽钢/工字钢/等边角钢 与 GB/T 11263 H型钢）"),
        )
    })?;
    let length_mm = input.beam_length_mm.unwrap_or(1000.0);
    if !length_mm.is_finite() || !(50.0..=12000.0).contains(&length_mm) {
        return Err(invalid("beam_length_mm", "型钢长度需在 50 ~ 12000 mm 之间"));
    }

    let safe_tag: String = spec
        .designation
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    control::progress(
        0.2,
        &format!(
            "创建热轧型钢 {}：{} {} L={length_mm:.0}",
            ctx.id, spec.standard, spec.designation
        ),
    );
    let (cid, cname, bname) = create_component(&format!("STEEL_{safe_tag}_L{length_mm:.0}"))?;

    let pts = structural_steel_section_points(&spec);
    let sk_name = format!("Sk_SteelSec_{cid}");
    cmd(
        "sketch.create",
        json!({
            "plane": {
                "origin": ctx.mount_base,
                "x_dir": ctx.d,
                "y_dir": ctx.v,
            },
            "name": sk_name,
        }),
    )?;
    cmd("sketch.line", json!({ "points": pts, "closed": true }))?;
    cmd(
        "solid.extrude",
        json!({
            "sketch": sk_name,
            "distance": length_mm,
            "start_offset": -length_mm * 0.5,
            "direction": "positive",
            "operation": "new",
            "body_name": bname,
        }),
    )?;

    let cat_cn = steel_category_cn(spec.category);
    let mass_kg = ((spec.weight_kg_per_m * length_mm * 1e-3) * 100.0).round() / 100.0;
    params.insert("standard".into(), json!(spec.standard));
    params.insert("steel_category".into(), json!(cat_cn));
    params.insert("steel_designation".into(), json!(spec.designation));
    params.insert("beam_length_mm".into(), json!(length_mm));
    params.insert("weight_kg_per_m".into(), json!(spec.weight_kg_per_m));
    params.insert("mass_kg".into(), json!(mass_kg));
    Ok((
        cname,
        bname,
        format!(
            "{} {} {} L={length_mm:.0} ({mass_kg:.2} kg)",
            spec.standard, cat_cn, spec.designation
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fitting_masses_and_steel_profiles_are_valid() {
        assert!(tee_mass_kg(114.3, 6.0, 105.0, 105.0, 7850.0) > 3.0);
        assert!(tee_mass_kg(1219.0, 12.0, 889.0, 838.0, 7850.0) > 600.0);
        assert!(reducer_mass_kg(168.3, 114.3, 7.0, 140.0, 7850.0) > 2.0);
        assert!(pipe_cap_mass_kg(114.3, 6.0, 64.0, 7850.0) > 0.8);

        let c10 = catalog::find_structural_steel("[10").unwrap();
        assert_eq!(structural_steel_section_points(&c10).len(), 8);
        let l50 = catalog::find_structural_steel("L50x5").unwrap();
        assert_eq!(structural_steel_section_points(&l50).len(), 6);
        let h200 = catalog::find_structural_steel("HM200x150").unwrap();
        assert_eq!(structural_steel_section_points(&h200).len(), 12);
    }
}
