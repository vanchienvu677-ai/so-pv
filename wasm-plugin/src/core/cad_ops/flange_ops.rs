//! 法兰密封面、环形切割/拉伸与径向筋板建模原语。

use super::*;

/// 在目标实体 `target_body` 上沿 `axis` 执行同心圆环（内径 `inner_r`、外径 `outer_r`、高度 `height`）的布尔 `operation`（`"join"` 或 `"cut"`）。
/// 常用于精确生成标准缠绕垫片、`T` 榫环、`G` 槽环、`FM` 凹面等密封特征。
#[allow(clippy::too_many_arguments)]
pub(crate) fn annular_ring_op(
    target_body: &str,
    ring_tag: &str,
    base: [f64; 3],
    axis: [f64; 3],
    inner_r: f64,
    outer_r: f64,
    height: f64,
    operation: &str,
) -> Result<(), PluginError> {
    if outer_r <= inner_r + 0.5 || height <= 0.1 {
        return Ok(());
    }
    let ring_b = format!("{target_body}_{}", cn_feature_prefix(ring_tag));
    cmd(
        "solid.cylinder",
        json!({
            "radius": outer_r,
            "height": height,
            "base": base,
            "axis": axis,
            "operation": "new",
            "body_name": ring_b,
        }),
    )?;
    if inner_r > 0.5 {
        let cut_base = [
            base[0] - axis[0] * 1.5,
            base[1] - axis[1] * 1.5,
            base[2] - axis[2] * 1.5,
        ];
        cmd(
            "solid.cylinder",
            json!({
                "radius": inner_r,
                "height": height + 3.0,
                "base": cut_base,
                "axis": axis,
                "operation": "cut",
                "targets": [ring_b],
            }),
        )?;
    }
    cmd(
        "solid.combine",
        json!({
            "target": target_body,
            "tools": [ring_b],
            "operation": operation,
            "keep_tools": false,
        }),
    )?;
    Ok(())
}


/// 按国标密封面代号（FF/RF/M/MFM/FM/T/TG/G/RJ）在管法兰端面精建凸台或环槽。
/// `face_origin` 为法兰端面中心，`axis` 指向法兰外侧，`bore_id_mm` 为中孔内径（盲板可传 `0.0`）。
#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_pipe_flange_facing(
    target_body: &str,
    tag_prefix: &str,
    face_origin: [f64; 3],
    axis: [f64; 3],
    facing: &str,
    rating: &str,
    dn: f64,
    rf_od_mm: f64,
    rf_height_mm: f64,
    bore_id_mm: f64,
) -> Result<(), PluginError> {
    let face_u = facing.trim().to_ascii_uppercase();
    if face_u == "FF" {
        return Ok(());
    }
    let pt_off = |dist: f64| {
        [
            face_origin[0] + axis[0] * dist,
            face_origin[1] + axis[1] * dist,
            face_origin[2] + axis[2] * dist,
        ]
    };
    let bore_r = (bore_id_mm * 0.5).max(0.0);

    if face_u == "RF" {
        return annular_ring_op(
            target_body,
            &format!("{tag_prefix}_突面"),
            pt_off(-0.5),
            axis,
            bore_r,
            rf_od_mm * 0.5,
            rf_height_mm + 0.5,
            "join",
        );
    }

    if face_u == "RJ" {
        let (face_d, face_e) =
            crate::catalog::rj_facing_dims(rating, dn).unwrap_or((rf_od_mm, 6.35));
        annular_ring_op(
            target_body,
            &format!("{tag_prefix}_环槽面"),
            pt_off(-0.5),
            axis,
            bore_r,
            face_d * 0.5,
            face_e + 0.5,
            "join",
        )?;
        let class_num = crate::catalog::parse_rating_num(rating);
        if let Some(rtj) = crate::catalog::hgt20612_rtj_gasket(dn, class_num) {
            let g_depth = (rtj.height_h_mm * 0.5).clamp(4.0, face_e);
            let gr_in = ((rtj.pitch_dia_mm - rtj.width_a_mm) * 0.5).max(bore_r + 1.0);
            let gr_out = (rtj.pitch_dia_mm + rtj.width_a_mm) * 0.5;
            annular_ring_op(
                target_body,
                &format!("{tag_prefix}_环槽"),
                pt_off(face_e - g_depth),
                axis,
                gr_in,
                gr_out,
                g_depth + 1.0,
                "cut",
            )?;
        }
        return Ok(());
    }

    let (std_d, f2_fb, f3_fb) = crate::catalog::facing_dims(rating, dn).ok_or_else(|| {
        invalid(
            "facing",
            format!("DN{dn:.0} ({rating}) 的 {facing} 密封面尺寸不在 HG/T 20592/20615 覆盖范围"),
        )
    })?;
    let (w, x, y, z, f2, f3) = crate::catalog::facing_wxyz_dims(rating, dn).unwrap_or_else(|| {
        let span = (std_d - bore_id_mm.max(dn) - 10.0).clamp(10.0, 26.0);
        let x_fb = (std_d - 6.0).max(bore_id_mm + 8.0);
        let w_fb = (x_fb - span).max(bore_id_mm + 4.0);
        (w_fb, x_fb, x_fb + 1.0, (w_fb - 1.0).max(bore_id_mm + 2.0), f2_fb, f3_fb)
    });

    match face_u.as_str() {
        "M" | "MFM" => annular_ring_op(
            target_body,
            &format!("{tag_prefix}_凸面"),
            pt_off(-0.5),
            axis,
            bore_r,
            x * 0.5,
            f2 + 0.5,
            "join",
        ),
        "FM" => {
            // 凹面：直接在端面内侧按直径 Y 切深 f3 的中心凹窝（外缘保留平齐基准端面，无额外外凸）
            let cut_h = f3.min(6.0);
            cmd(
                "solid.cylinder",
                json!({
                    "radius": y * 0.5,
                    "height": cut_h + 1.0,
                    "base": pt_off(-cut_h),
                    "axis": axis,
                    "operation": "cut",
                    "targets": [target_body],
                }),
            )?;
            Ok(())
        }
        "T" => {
            // 榫面：在基准端面上突出环形凸榫（内径 W，外径 X，总高严格等于 f2）
            annular_ring_op(
                target_body,
                &format!("{tag_prefix}_榫环"),
                pt_off(-0.5),
                axis,
                (w * 0.5).max(bore_r + 0.5),
                x * 0.5,
                f2 + 0.5,
                "join",
            )
        }
        "TG" | "G" => {
            // 槽面：直接在基准端面内径 Z 与外径 Y 之间切深 f3 的环形密封槽
            annular_ring_op(
                target_body,
                &format!("{tag_prefix}_密封槽"),
                pt_off(-f3),
                axis,
                (z * 0.5).max(bore_r + 0.5),
                y * 0.5,
                f3 + 1.0,
                "cut",
            )
        }
        _ => Err(invalid(
            "facing",
            format!("密封面 {facing} 不支持；可选 RF/FF/M/MFM/FM/T/TG/G/RJ"),
        )),
    }
}


/// 沿轴线 `axis`（起点 `origin`）生成 `count` 块均布径向直角三角形焊接筋板，合并到 `target_body`。
/// `axis_x_span` 沿管外壁伸出长度，`radial_span` 沿壁面径向向外高度，`thickness` 为筋板厚度。
#[allow(clippy::too_many_arguments)]
pub(crate) fn add_radial_gusset_ring(
    target_body: &str,
    tag_prefix: &str,
    origin: [f64; 3],
    axis: [f64; 3],
    u_vec: [f64; 3],
    v_vec: [f64; 3],
    inner_r: f64,
    radial_span: f64,
    axial_span: f64,
    thickness: f64,
    count: u32,
) -> Result<(), PluginError> {
    if count == 0 || radial_span <= 2.0 || axial_span <= 2.0 {
        return Ok(());
    }
    // 首块筋板平面：x_dir 沿径向 u_vec（从贴壁处内嵌 2 mm 到外缘），y_dir 沿轴向 axis（高度 axial_span）
    let tag_cn = cn_feature_prefix(tag_prefix);
    let seed_b = format!("{target_body}_{tag_cn}_筋板0");
    let sk = format!("草图_筋板_{target_body}_{tag_cn}");
    let p_ori = [
        origin[0] + u_vec[0] * (inner_r - 2.0),
        origin[1] + u_vec[1] * (inner_r - 2.0),
        origin[2] + u_vec[2] * (inner_r - 2.0),
    ];
    cmd(
        "sketch.create",
        json!({
            "plane": {
                "origin": p_ori,
                "x_dir": u_vec,
                "y_dir": axis,
            },
            "name": sk,
        }),
    )?;
    // 直角三角形切角轮廓：底部外伸 radial_span + 2，靠管壁高 axial_span，顶部保留 6 mm 平肩贴焊
    let top_cut = (radial_span * 0.25).clamp(4.0, 12.0);
    let toe_h = (axial_span * 0.14).clamp(4.0, 10.0);
    cmd(
        "sketch.line",
        json!({
            "points": [
                [0.0, -2.0],
                [radial_span + 2.0, -2.0],
                [radial_span + 2.0, toe_h],
                [top_cut, axial_span],
                [0.0, axial_span],
            ],
            "closed": true,
        }),
    )?;
    cmd(
        "solid.extrude",
        json!({
            "sketch": sk,
            "distance": thickness,
            "start_offset": -thickness * 0.5,
            "direction": "positive",
            "operation": "new",
            "body_name": seed_b,
        }),
    )?;
    let _ = v_vec;
    let mut tools = vec![seed_b.clone()];
    if count > 1 {
        if let Ok(pat) = cmd(
            "solid.pattern.circular",
            json!({
                "bodies": [seed_b],
                "axis": { "origin": origin, "dir": axis },
                "count": count,
                "angle": "360 deg",
                "body_name_template": format!("{target_body}_{tag_cn}_筋板{{i}}"),
                "body_name_start": 1,
            }),
        ) {
            if let Some(arr) = pat.get("created_bodies").and_then(|v| v.as_array()) {
                for v in arr {
                    if let Some(s) = v.as_str() {
                        tools.push(s.to_string());
                    }
                }
            }
        }
    }
    cmd(
        "solid.combine",
        json!({
            "target": target_body,
            "tools": tools,
            "operation": "join",
            "touching": "one_body",
            "keep_tools": false,
        }),
    )?;
    Ok(())
}

