//! 宿主 CAD 高层建模原语、子操作回滚与调用预算（SolidCraft 256 host_calls 约束）。

use crate::core::context::{self, RollbackResources};
use crate::craft::plugin::types::PluginError;
use crate::error::{failed, invalid};
use crate::schema::MainComponent;
use crate::store::{self, cmd};
use crate::topology;
use serde_json::json;

/// SolidCraft 宿主调用预算常量（对应 `docs/plugin-runtime.md` & `docs/plugins.md`）。
#[allow(dead_code)]
pub struct HostBudget;

#[allow(dead_code)]
impl HostBudget {
    /// 普通命令入口默认 `host_calls` 硬上限。
    pub const FAST_COMMAND_MAX_CALLS: u32 = 256;
    /// 普通命令单次建议预留安全余量（避免贴边触发 `LimitExceeded`）。
    pub const FAST_COMMAND_SAFE_CALLS: u32 = 220;
    /// `"job": true` 长任务入口宿主最低 `host_calls` 额度。
    pub const LONG_JOB_MIN_CALLS: u32 = 1_048_576;
}

/// 内层 Err 是已清理的子操作失败，外层 Err 必须结束整次入口，由宿主撤销。
pub(crate) fn try_with_rollback<T>(
    f: impl FnOnce() -> Result<T, PluginError>,
) -> Result<Result<T, PluginError>, PluginError> {
    let before = store::raw_document()?;
    context::with_mut(|ctx| ctx.rollback = Some(RollbackResources::default()));
    let result = f();
    let resources = context::with_mut(|ctx| ctx.rollback.take()).unwrap_or_default();
    if matches!(
        result,
        Err(PluginError::Cancelled | PluginError::LimitExceeded(_))
    ) {
        return result.map(Ok);
    }
    if result.is_err() {
        for id in resources.components.into_iter().rev() {
            cmd("component.delete", json!({ "component": id }))?;
        }
        for name in resources.parameters.into_iter().rev() {
            cmd("parameters.delete", json!({ "name": name }))?;
        }
        if store::raw_document()? != before {
            cmd("storage.set", json!({ "document": before }))?;
        }
    }
    Ok(result)
}

pub(crate) fn create_component(tag: &str) -> Result<(u64, String, String), PluginError> {
    let created = cmd("component.create", json!({ "parent": 0, "activate": true }))?;
    let id = created
        .get("component")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| failed("component.create", "返回值缺少 component ID"))?;
    context::with_mut(|ctx| {
        if let Some(resources) = ctx.rollback.as_mut() {
            resources.components.push(id);
        }
    });
    let name = format!("{tag}_c{id}");
    let body = format!("{tag}_Body_{id}");
    cmd("component.rename", json!({ "component": id, "name": name }))?;
    Ok((id, name, body))
}

pub(crate) fn rotate_vertical_bodies(bodies: &[&str]) -> Result<(), PluginError> {
    if bodies.is_empty() {
        return Ok(());
    }
    cmd(
        "solid.move",
        json!({
            "bodies": bodies,
            "origin": [0.0, 0.0, 0.0],
            "axis": [0.0, 1.0, 0.0],
            "angle": -90.0,
        }),
    )?;
    Ok(())
}

/// 用 1 次 `solid.cylinder(cut)` + 1 次 `solid.pattern.circular` 在法兰上批量切除均布螺栓孔，
/// 将原先每孔 1 次宿主调用（4~48 次）压缩为固定 2 次，满足 SolidCraft 256 host_calls 硬上限。
#[allow(clippy::too_many_arguments)]
pub(crate) fn cut_bolt_circle_pattern(
    target_body: &str,
    feat_prefix: &str,
    axis_origin: [f64; 3],
    axis_dir: [f64; 3],
    u_vec: [f64; 3],
    v_vec: [f64; 3],
    bolt_circle_r: f64,
    hole_r: f64,
    cut_start_along_axis: f64,
    cut_height: f64,
    bolt_count: u32,
    straddle_half_pitch: bool,
) -> Result<(), PluginError> {
    if bolt_count == 0 {
        return Ok(());
    }
    let th0 = if straddle_half_pitch {
        std::f64::consts::PI / (bolt_count as f64)
    } else {
        0.0
    };
    let radial = [
        th0.cos() * u_vec[0] + th0.sin() * v_vec[0],
        th0.cos() * u_vec[1] + th0.sin() * v_vec[1],
        th0.cos() * u_vec[2] + th0.sin() * v_vec[2],
    ];
    let hole_base = [
        axis_origin[0] + axis_dir[0] * cut_start_along_axis + bolt_circle_r * radial[0],
        axis_origin[1] + axis_dir[1] * cut_start_along_axis + bolt_circle_r * radial[1],
        axis_origin[2] + axis_dir[2] * cut_start_along_axis + bolt_circle_r * radial[2],
    ];
    let seed_name = format!("{feat_prefix}_bh0");
    let res = cmd(
        "solid.cylinder",
        json!({
            "name": seed_name,
            "radius": hole_r,
            "height": cut_height,
            "base": hole_base,
            "axis": axis_dir,
            "operation": "cut",
            "targets": [target_body],
        }),
    )?;
    if bolt_count > 1 {
        let feat_name = res
            .get("feature")
            .or_else(|| res.get("name"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(&seed_name);
        cmd(
            "solid.pattern.circular",
            json!({
                "features": [feat_name],
                "axis": { "origin": axis_origin, "dir": axis_dir },
                "count": bolt_count,
                "angle": "360 deg",
            }),
        )?;
    }
    Ok(())
}

pub(crate) fn add_param(name: &str, value_mm: f64) -> Result<(), PluginError> {
    cmd(
        "parameters.add",
        json!({ "name": name, "expression": format!("{value_mm} mm") }),
    )?;
    context::with_mut(|ctx| {
        if let Some(resources) = ctx.rollback.as_mut() {
            resources.parameters.push(name.to_string());
        }
    });
    Ok(())
}

/// 原位重建沿原槽位定位，普通插入沿装配末端定位。
pub(crate) fn main_insertion_point(
    doc: &crate::schema::Document,
) -> Result<(f64, Option<&MainComponent>), PluginError> {
    let main = doc
        .assembly()
        .map(|a| a.main_components.as_slice())
        .unwrap_or_default();
    let index = crate::reconcile::edit_main_index().unwrap_or(main.len());
    let prefix = main
        .get(..index)
        .ok_or_else(|| invalid("edit_id", "原构件槽位已改变"))?;
    let slots = topology::layout(prefix).map_err(|e| invalid("assembly", e))?;
    Ok((
        slots.last().map(|slot| slot.end_mm()).unwrap_or(0.0),
        prefix.last(),
    ))
}

/// 给定单位轴向 `axis`，构造右手正交基 `(u, v)`，满足 `u × v = axis`。
#[allow(dead_code)]
pub(crate) fn ortho_basis(axis: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    let ref_v = if axis[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let u_raw = [
        axis[1] * ref_v[2] - axis[2] * ref_v[1],
        axis[2] * ref_v[0] - axis[0] * ref_v[2],
        axis[0] * ref_v[1] - axis[1] * ref_v[0],
    ];
    let u_len = (u_raw[0] * u_raw[0] + u_raw[1] * u_raw[1] + u_raw[2] * u_raw[2])
        .sqrt()
        .max(1e-9);
    let u = [u_raw[0] / u_len, u_raw[1] / u_len, u_raw[2] / u_len];
    let v = [
        axis[1] * u[2] - axis[2] * u[1],
        axis[2] * u[0] - axis[0] * u[2],
        axis[0] * u[1] - axis[1] * u[0],
    ];
    (u, v)
}

/// 根据螺纹公称直径（mm）查 GB/T 6170 / NB/T 47027-2012 标准六角螺母（对边宽度 s, 螺母高度 m）。
pub(crate) fn hex_nut_dims_mm(bolt_dia_mm: f64) -> (f64, f64) {
    let dia = bolt_dia_mm.round() as u32;
    match dia {
        0..=10 => (16.0, 8.4),
        11..=12 => (18.0, 10.8),
        13..=14 => (21.0, 12.8),
        15..=16 => (24.0, 14.8),
        17..=20 => (30.0, 18.0),
        21..=22 => (34.0, 19.4),
        23..=24 => (36.0, 21.5),
        25..=27 => (41.0, 23.8),
        28..=30 => (46.0, 25.6),
        31..=33 => (50.0, 28.7),
        34..=36 => (55.0, 31.0),
        37..=39 => (60.0, 33.4),
        40..=42 => (65.0, 34.0),
        43..=45 => (70.0, 36.0),
        46..=48 => (75.0, 38.0),
        49..=52 => (80.0, 42.0),
        53..=56 => (85.0, 45.0),
        57..=60 => (90.0, 48.0),
        61..=64 => (95.0, 51.0),
        65..=68 => (100.0, 54.0),
        _ => (bolt_dia_mm * 1.5, (bolt_dia_mm * 0.85).clamp(10.0, 72.0)),
    }
}

/// 根据螺栓公称直径（mm）查 GB/T 97.1-2002 平垫圈标准尺寸（外径 d2, 厚度 h）。
pub(crate) fn washer_dims_mm(bolt_dia_mm: f64) -> (f64, f64) {
    let dia = bolt_dia_mm.round() as u32;
    match dia {
        0..=10 => (20.0, 2.0),
        11..=12 => (24.0, 2.5),
        13..=14 => (28.0, 2.5),
        15..=16 => (30.0, 3.0),
        17..=20 => (37.0, 3.0),
        21..=22 => (39.0, 3.0),
        23..=24 => (44.0, 4.0),
        25..=27 => (50.0, 4.0),
        28..=30 => (56.0, 4.0),
        31..=33 => (60.0, 5.0),
        34..=36 => (66.0, 5.0),
        37..=39 => (72.0, 6.0),
        40..=42 => (78.0, 7.0),
        43..=45 => (85.0, 7.0),
        46..=48 => (92.0, 8.0),
        49..=52 => (98.0, 8.0),
        _ => (bolt_dia_mm * 1.9, (bolt_dia_mm * 0.16).clamp(3.0, 10.0)),
    }
}

/// 沿着指定端面法线 `axis` 创建一颗正六角螺母并合并到目标实体 `target_body`。
/// `origin` 为螺母贴合平面中心点，`nut_h` 为沿 `axis` 正向的拉伸高度。
#[allow(clippy::too_many_arguments)]
pub(crate) fn join_hex_nut(
    sk_name: &str,
    origin: [f64; 3],
    axis: [f64; 3],
    u_vec: [f64; 3],
    v_vec: [f64; 3],
    across_flats_s: f64,
    nut_h: f64,
    target_body: &str,
) -> Result<(), PluginError> {
    // 正六边形外接圆半径 R = s / sqrt(3)
    let r_circ = across_flats_s / 3.0_f64.sqrt();
    let mut pts = Vec::with_capacity(6);
    for i in 0..6 {
        let th = (i as f64) * std::f64::consts::FRAC_PI_3;
        pts.push([r_circ * th.cos(), r_circ * th.sin()]);
    }
    cmd(
        "sketch.create",
        json!({
            "plane": {
                "origin": origin,
                "x_dir": u_vec,
                "y_dir": v_vec,
            },
            "name": sk_name,
        }),
    )?;
    cmd("sketch.line", json!({ "points": pts, "closed": true }))?;
    cmd(
        "solid.extrude",
        json!({
            "sketch": sk_name,
            "distance": nut_h,
            "direction": "positive",
            "operation": "join",
            "targets": [target_body],
        }),
    )?;
    let _ = axis;
    Ok(())
}

/// 在法兰螺栓孔中心圆上生成标准“等长螺柱 + 垫圈 + 正六角双螺母”环形阵列（以种子 + `solid.pattern.circular` 一次完成）。
/// - `axis_origin` 为轴心参考原点（沿 `axis` 偏移 `stud_start_off`、各 `nut_offsets`、各 `washer_offsets` 定位）。
/// - `with_washer` 为真时在每个螺母紧贴法兰面的一侧附加 GB/T 97.1 平垫圈。
#[allow(clippy::too_many_arguments)]
pub(crate) fn add_stud_hex_nuts_ring(
    target_body: &str,
    tag_prefix: &str,
    axis_origin: [f64; 3],
    axis: [f64; 3],
    u_vec: [f64; 3],
    v_vec: [f64; 3],
    bolt_circle_r: f64,
    bolt_dia_mm: f64,
    stud_start_off: f64,
    stud_len: f64,
    nut_offsets: &[f64],
    washer_offsets: &[f64],
    count: u32,
    straddle_half_pitch: bool,
) -> Result<(), PluginError> {
    if count == 0 {
        return Ok(());
    }
    let th0 = if straddle_half_pitch {
        std::f64::consts::PI / (count as f64)
    } else {
        0.0
    };
    let radial = [
        th0.cos() * u_vec[0] + th0.sin() * v_vec[0],
        th0.cos() * u_vec[1] + th0.sin() * v_vec[1],
        th0.cos() * u_vec[2] + th0.sin() * v_vec[2],
    ];
    let pt_off = |off: f64| {
        [
            axis_origin[0] + axis[0] * off + bolt_circle_r * radial[0],
            axis_origin[1] + axis[1] * off + bolt_circle_r * radial[1],
            axis_origin[2] + axis[2] * off + bolt_circle_r * radial[2],
        ]
    };
    let (nut_s, nut_h) = hex_nut_dims_mm(bolt_dia_mm);
    let (washer_od, washer_t) = washer_dims_mm(bolt_dia_mm);
    let seed = format!("{target_body}_{tag_prefix}_st0");
    cmd(
        "solid.cylinder",
        json!({
            "radius": (bolt_dia_mm * 0.5).max(3.0),
            "height": stud_len,
            "base": pt_off(stud_start_off),
            "axis": axis,
            "operation": "new",
            "body_name": seed,
        }),
    )?;
    for &w_off in washer_offsets {
        cmd(
            "solid.cylinder",
            json!({
                "radius": washer_od * 0.5,
                "height": washer_t,
                "base": pt_off(w_off),
                "axis": axis,
                "operation": "join",
                "targets": [seed],
            }),
        )?;
    }
    for (idx, &n_off) in nut_offsets.iter().enumerate() {
        join_hex_nut(
            &format!("Sk_{target_body}_{tag_prefix}_N{idx}"),
            pt_off(n_off),
            axis,
            u_vec,
            v_vec,
            nut_s,
            nut_h,
            &seed,
        )?;
    }
    let mut tools = vec![seed.clone()];
    if count > 1 {
        if let Ok(pat) = cmd(
            "solid.pattern.circular",
            json!({
                "bodies": [seed],
                "axis": { "origin": axis_origin, "dir": axis },
                "count": count,
                "angle": "360 deg",
                "body_name_template": format!("{target_body}_{tag_prefix}_st{{i}}"),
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
    let _ = cmd(
        "solid.combine",
        json!({
            "target": target_body,
            "tools": tools,
            "operation": "join",
            "touching": "one_body",
            "keep_tools": false,
        }),
    );
    Ok(())
}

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
    let ring_b = format!("{target_body}_{ring_tag}");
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
            &format!("{tag_prefix}_rf"),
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
            &format!("{tag_prefix}_rj"),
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
                &format!("{tag_prefix}_rj_gr"),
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
            format!("DN{dn:.0} ({rating}) 的 {facing} 密封面尺寸不在 HG/T 20592-2009 覆盖范围"),
        )
    })?;
    let (w, x, y, z, f2, f3) = crate::catalog::facing_wxyz_dims(dn).unwrap_or_else(|| {
        let span = (std_d - bore_id_mm.max(dn) - 10.0).clamp(10.0, 26.0);
        let x_fb = (std_d - 6.0).max(bore_id_mm + 8.0);
        let w_fb = (x_fb - span).max(bore_id_mm + 4.0);
        (w_fb, x_fb, x_fb + 1.0, (w_fb - 1.0).max(bore_id_mm + 2.0), f2_fb, f3_fb)
    });

    match face_u.as_str() {
        "M" | "MFM" => annular_ring_op(
            target_body,
            &format!("{tag_prefix}_m"),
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
                &format!("{tag_prefix}_t_ring"),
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
                &format!("{tag_prefix}_g_groove"),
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
    let seed_b = format!("{target_body}_{tag_prefix}_g0");
    let sk = format!("Sk_{target_body}_{tag_prefix}_g0");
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
                "body_name_template": format!("{target_body}_{tag_prefix}_g{{i}}"),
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

#[cfg(test)]
mod fastener_tests {
    use super::{hex_nut_dims_mm, washer_dims_mm};

    #[test]
    fn hex_nut_and_washer_standards_match_gb6170_and_gb97() {
        let mut prev_s = 0.0;
        let mut prev_w = 0.0;
        for &d in &[10.0, 12.0, 16.0, 20.0, 24.0, 27.0, 30.0, 36.0, 42.0, 48.0, 52.0] {
            let (s, m) = hex_nut_dims_mm(d);
            let (w_od, w_t) = washer_dims_mm(d);
            assert!(s > d * 1.4 && s < w_od + 12.0, "M{d}: s={s}, w_od={w_od}");
            assert!(m > d * 0.7 && m <= d * 1.0, "M{d}: m={m}");
            assert!(w_od > s, "平垫圈外径须大于六角对边宽 s: M{d}");
            assert!(w_t >= 2.0 && w_t <= 10.0);
            assert!(s > prev_s && w_od > prev_w);
            prev_s = s;
            prev_w = w_od;
        }
        assert_eq!(hex_nut_dims_mm(16.0), (24.0, 14.8));
        assert_eq!(hex_nut_dims_mm(24.0), (36.0, 21.5));
        assert_eq!(washer_dims_mm(24.0), (44.0, 4.0));
    }
}
