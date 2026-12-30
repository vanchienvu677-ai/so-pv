//! GB/T 12459-2025 90° 对焊弯头建造器与理论质量。

use super::*;

/// 按 GB/T 12459-2025 / GB/T 17395 估算标准对焊弯头默认壁厚（Sch40 量级）。
pub(crate) fn default_elbow_wall_mm(dn_mm: u32) -> f64 {
    match dn_mm {
        0..=20 => 3.0,
        21..=32 => 3.5,
        33..=50 => 4.0,
        51..=80 => 5.0,
        81..=100 => 6.0,
        101..=150 => 7.0,
        151..=200 => 8.0,
        201..=300 => 10.0,
        301..=450 => 12.0,
        451..=600 => 14.0,
        601..=900 => 16.0,
        _ => 18.0,
    }
}


/// 90° 钢制对焊弯头物理理论净重（kg）：`π·(Ro² - Ri²)·(π/2·R)·ρ`。
pub(crate) fn elbow_mass_kg(pipe_od_mm: f64, wall_mm: f64, bend_r_mm: f64, rho_kg_m3: f64) -> f64 {
    let r_o = pipe_od_mm * 0.5;
    let r_i = (r_o - wall_mm).max(0.0);
    let arc_len = 0.5 * PI * bend_r_mm;
    let vol_mm3 = PI * (r_o * r_o - r_i * r_i).max(0.0) * arc_len;
    (vol_mm3 * 1e-9 * rho_kg_m3 * 100.0).round() / 100.0
}


pub(super) fn sketch_closed_circle_xz(sk_name: &str, cx: f64, r: f64) -> Result<(), PluginError> {
    cmd("sketch.create", json!({ "plane": "XZ", "name": sk_name }))?;
    cmd(
        "sketch.arc.center_point",
        json!({
            "center": [cx, 0.0],
            "start": [cx - r, 0.0],
            "end": [cx + r, 0.0],
            "clockwise": true,
        }),
    )?;
    cmd(
        "sketch.arc.center_point",
        json!({
            "center": [cx, 0.0],
            "start": [cx + r, 0.0],
            "end": [cx - r, 0.0],
            "clockwise": true,
        }),
    )?;
    Ok(())
}


/// 钢制 90° 对焊弯头（GB/T 12459-2025 表 2 长半径 1.5D / 表 5 短半径 1.0D）：
/// 解析圆环回转实体，入口端面贴合 `mount_base` 并沿 `d` 外伸，平滑转弯 90° 朝向容器轴向 `+X`（封头顶点安装时朝径向）。
pub(in crate::builders::accessory) fn build_elbow(
    ctx: &AccessoryCtx<'_>,
    params: &mut Map<String, Value>,
) -> Result<(String, String, String), PluginError> {
    let input = ctx.input;
    let id = ctx.id;
    let mount_base = ctx.mount_base;
    let preview = ctx.preview;

    let dn = input.dn.unwrap_or(100.0).round() as u32;
    let spec = crate::standards::data::fittings_safety_data::find_elbow(dn).ok_or_else(|| {
        invalid(
            "dn",
            format!("GB/T 12459-2025 未找到 DN{dn} 对焊弯头（标准覆盖 DN15~DN1500）"),
        )
    })?;

    let radius_kind = input
        .elbow_radius_kind
        .as_deref()
        .unwrap_or("LR")
        .trim()
        .to_ascii_uppercase();
    if radius_kind != "LR" && radius_kind != "SR" {
        return Err(invalid(
            "elbow_radius_kind",
            "弯头曲率半径型式仅支持 LR（长半径 1.5D）或 SR（短半径 1.0D）",
        ));
    }
    let bend_r = if radius_kind == "SR" {
        if spec.short_radius_a_mm <= 0.0 {
            return Err(invalid(
                "elbow_radius_kind",
                format!(
                    "GB/T 12459-2025 表 5 中 DN{} 无短半径（1.0D）规格，请改用长半径 LR",
                    spec.dn_mm
                ),
            ));
        }
        spec.short_radius_a_mm
    } else {
        spec.long_radius_a_mm
    };

    let series = input
        .pipe_series
        .as_deref()
        .unwrap_or("A")
        .trim()
        .to_ascii_uppercase();
    if series != "A" && series != "B" {
        return Err(invalid("pipe_series", "钢管外径系列仅支持 A（I 系列）或 B（II 系列）"));
    }
    let pipe_od = if series == "B" {
        if spec.od_series_ii_mm <= 0.0 {
            return Err(invalid(
                "pipe_series",
                format!(
                    "GB/T 12459-2025 中 DN{} 无 B（II）系列外径，请改用 A（I）系列",
                    spec.dn_mm
                ),
            ));
        }
        spec.od_series_ii_mm
    } else {
        spec.od_series_i_mm
    };

    let wall_t = input
        .wall_thickness_mm
        .unwrap_or_else(|| default_elbow_wall_mm(spec.dn_mm));
    if !wall_t.is_finite() || wall_t < 1.5 || wall_t >= pipe_od * 0.4 {
        return Err(invalid(
            "wall_thickness_mm",
            format!(
                "弯头壁厚须在 1.5 ~ {:.1} mm 之间",
                (pipe_od * 0.4).max(2.0)
            ),
        ));
    }

    let r_pipe_out = pipe_od * 0.5;
    let r_pipe_in = (r_pipe_out - wall_t).max(2.0);
    control::progress(
        0.2,
        &format!(
            "创建 90° 对焊弯头 {id}：GB/T 12459-2025 DN{} {radius_kind} R={bend_r:.0}",
            spec.dn_mm
        ),
    );
    let (cid, cname, bname) =
        create_component(&format!("ELBOW_90_{}_DN{}", radius_kind, spec.dn_mm))?;

    // 1) 在 XZ 平面画外圆，绕世界 Z 轴回转 +90°：
    //    θ=0° 时端面中心在 (bend_r, 0, 0)、切向 +Y；θ=90° 时端面中心在 (0, bend_r, 0)、切向 -X。
    let sk_out = format!("草图_弯头外轮廓_{cid}");
    sketch_closed_circle_xz(&sk_out, bend_r, r_pipe_out)?;
    cmd(
        "solid.revolve",
        json!({
            "sketch": sk_out,
            "axis": { "type": "world", "axis": "Z" },
            "angle": 90.0,
            "profiles": "all",
            "operation": "new",
            "body_name": bname,
        }),
    )?;

    // 2) 非预览模式下，用略超出两端 1° 的解析圆环回转内孔布尔切除，避免端面共面残膜
    if !preview {
        let sk_in = format!("草图_弯头内孔_{cid}");
        let bore_body = format!("{bname}_内孔");
        sketch_closed_circle_xz(&sk_in, bend_r, r_pipe_in)?;
        cmd(
            "solid.revolve",
            json!({
                "sketch": sk_in,
                "axis": { "type": "world", "axis": "Z" },
                "angle": 92.0,
                "profiles": "all",
                "operation": "new",
                "body_name": bore_body,
            }),
        )?;
        cmd(
            "solid.move",
            json!({
                "bodies": [bore_body],
                "origin": [0.0, 0.0, 0.0],
                "axis": [0.0, 0.0, 1.0],
                "angle": -1.0,
            }),
        )?;
        cmd(
            "solid.combine",
            json!({
                "target": bname,
                "tools": [bore_body],
                "operation": "cut",
                "keep_tools": false,
            }),
        )?;
    }

    // 3) 刚体变换就位：
    //    先平移 (-bend_r, 0, 0) 使入口中心落于原点、入口切向 +Y、出口切向 -X；
    //    再绕 Y 轴转 180° 使出口切向翻至 +X（入口中心仍在原点、入口切向仍为 +Y）。
    cmd(
        "solid.move",
        json!({
            "bodies": [bname],
            "translate": [-bend_r, 0.0, 0.0],
        }),
    )?;
    cmd(
        "solid.move",
        json!({
            "bodies": [bname],
            "origin": [0.0, 0.0, 0.0],
            "axis": [0.0, 1.0, 0.0],
            "angle": 180.0,
        }),
    )?;

    if ctx.is_head {
        // 封头顶点：d = [±1, 0, 0]，绕 Z 轴转 ∓90° 使入口切向 +Y 对齐 ±X，再绕 X 轴按方位角定出口方向
        let z_ang = if ctx.d[0] >= 0.0 { -90.0 } else { 90.0 };
        cmd(
            "solid.move",
            json!({
                "bodies": [bname],
                "origin": [0.0, 0.0, 0.0],
                "axis": [0.0, 0.0, 1.0],
                "angle": z_ang,
            }),
        )?;
    }
    if input.angle_deg.abs() > 1e-6 {
        cmd(
            "solid.move",
            json!({
                "bodies": [bname],
                "origin": [0.0, 0.0, 0.0],
                "axis": [1.0, 0.0, 0.0],
                "angle": -input.angle_deg,
            }),
        )?;
    }
    cmd(
        "solid.move",
        json!({
            "bodies": [bname],
            "translate": mount_base,
        }),
    )?;

    let grade = params
        .get("material")
        .and_then(|v| v.as_str())
        .unwrap_or("Q345R");
    let rho = catalog::density_kg_m3(grade);
    let mass_kg = elbow_mass_kg(pipe_od, wall_t, bend_r, rho);

    params.insert("standard".into(), json!("GB/T 12459-2025"));
    params.insert("dn".into(), json!(spec.dn_mm));
    params.insert("elbow_radius_kind".into(), json!(radius_kind));
    params.insert("pipe_series".into(), json!(series));
    params.insert("pipe_od_mm".into(), json!(pipe_od));
    params.insert("wall_thickness_mm".into(), json!(wall_t));
    params.insert("bend_radius_mm".into(), json!(bend_r));
    params.insert("mass_kg".into(), json!(mass_kg));
    Ok((
        cname,
        bname,
        format!(
            "GB/T 12459-2025 90°E({radius_kind}) DN{} Φ{pipe_od:.1}×{wall_t:.1} R={bend_r:.0}",
            spec.dn_mm
        ),
    ))
}

