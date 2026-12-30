//! 搅拌器与传动装置 —— `insert-agitator`
//!
//! 生成完整 3D 传动组件与搅拌器总成（尺寸/质量来源与估算标注见 `standards/data/agitator_data.rs`）：
//! - 电机（GB/T 28575-2020 YE3 / JB/T 12628-2016 + GB/T 3836-2021 YBX3 立式 B5 法兰电机，含机壳、散热筋/风罩、接线盒）
//! - 减速机（BLD 摆线针轮源自 HG/T 3140-1978 / SEW R 同轴斜齿轮 / K 伞齿轮直角减速机，尺寸/质量为估算）
//! - 机架（HG/T 21566/21567-1995 DJ/SJ 灯笼机架，按轴径估算尺寸，未按原表 A/B 型重建）
//! - 轴封与底盖（HG/T 2098-2011 单/双端面机封或填料箱 + HG/T 21565-1995 安装底盖法兰）
//! - 联轴器（HG/T 21570-1995 D 型夹壳联轴器，尺寸/质量为估算）
//! - 搅拌轴与多层搅拌桨叶（桨叶型式引 HG/T 3796.1~12-2005，比例参考 HG/T 20569-2013）

use crate::catalog;
use crate::core::cad_ops::{append_sub_bodies, create_component, ortho_basis};
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::parent_resolve::resolve_parent;
use crate::schema::Attachment;
use crate::standards::data::agitator_data::{select_agitator_drive, AgitatorSelection};
use crate::store::{self, cmd};
use serde::Deserialize;
use serde_json::{json, Map, Value};

#[derive(Debug, Deserialize)]
struct AgitatorInput {
    parent_id: String,
    #[serde(default)]
    motor_series: Option<String>,
    #[serde(default)]
    motor_power_kw: Option<f64>,
    #[serde(default)]
    reducer_series: Option<String>,
    #[serde(default)]
    speed_rpm: Option<f64>,
    #[serde(default)]
    frame_type: Option<String>,
    #[serde(default)]
    seal_type: Option<String>,
    #[serde(default)]
    impeller_type: Option<String>,
    #[serde(default)]
    impeller_stages: Option<u32>,
    #[serde(default)]
    impeller_diam_mm: Option<f64>,
    #[serde(default)]
    shaft_diam_mm: Option<f64>,
    #[serde(default)]
    shaft_length_mm: Option<f64>,
    #[serde(default)]
    bottom_clearance_mm: Option<f64>,
    #[serde(default)]
    nozzle_height_mm: Option<f64>,
    #[serde(default)]
    axial_pos_mm: Option<f64>,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    if_revision: Option<u64>,
}

fn pt_along(origin: [f64; 3], dir: [f64; 3], dist: f64) -> [f64; 3] {
    [
        origin[0] + dir[0] * dist,
        origin[1] + dir[1] * dist,
        origin[2] + dir[2] * dist,
    ]
}

fn pt_comb(origin: [f64; 3], a: [f64; 3], da: f64, b: [f64; 3], db: f64) -> [f64; 3] {
    [
        origin[0] + a[0] * da + b[0] * db,
        origin[1] + a[1] * da + b[1] * db,
        origin[2] + a[2] * da + b[2] * db,
    ]
}

fn add_cyl(
    body_name: &str,
    base: [f64; 3],
    axis: [f64; 3],
    radius: f64,
    height: f64,
) -> Result<(), PluginError> {
    cmd(
        "solid.cylinder",
        json!({
            "radius": radius.max(2.0),
            "height": height.max(2.0),
            "base": base,
            "axis": axis,
            "operation": "new",
            "body_name": body_name,
        }),
    )?;
    Ok(())
}

/// 在单层桨叶位置生成对应型式的三维桨叶并加入 `tools` 列表。
#[allow(clippy::too_many_arguments)]
fn build_impeller_stage(
    prefix: &str,
    stage_idx: u32,
    center: [f64; 3],
    axis: [f64; 3],
    u_vec: [f64; 3],
    v_vec: [f64; 3],
    sel: &AgitatorSelection,
    tools: &mut Vec<String>,
) -> Result<(), PluginError> {
    let hub_r = (sel.shaft_diam_mm * 0.95).max(24.0);
    let hub_h = (sel.shaft_diam_mm * 1.5).clamp(45.0, 140.0);
    let imp_r = sel.impeller_diam_mm * 0.5;
    let blade_h = (sel.impeller_diam_mm * sel.impeller.blade_height_ratio).clamp(40.0, 420.0);
    let blade_t = sel.impeller.blade_thickness_mm;

    // 轮毂
    let hub_b = format!("{prefix}_hub_{stage_idx}");
    add_cyl(&hub_b, pt_along(center, axis, -hub_h * 0.5), axis, hub_r, hub_h)?;
    tools.push(hub_b);

    match sel.impeller.code {
        "turbine" => {
            // 涡轮圆盘
            let disc_b = format!("{prefix}_disc_{stage_idx}");
            add_cyl(
                &disc_b,
                pt_along(center, axis, -blade_t * 0.5),
                axis,
                (imp_r * 0.68).max(hub_r + 20.0),
                blade_t,
            )?;
            tools.push(disc_b);

            // 6 片均布直叶（1 片种子 + 圆形阵列）
            let b_len = (imp_r * 0.38).max(30.0);
            let seed_b = format!("{prefix}_tb_{stage_idx}_0");
            let sk = format!("Sk_{prefix}_tb_{stage_idx}");
            let b_ori = pt_comb(center, u_vec, imp_r - b_len, axis, -blade_h * 0.5);
            cmd(
                "sketch.create",
                json!({
                    "plane": { "origin": b_ori, "x_dir": u_vec, "y_dir": axis },
                    "name": sk,
                }),
            )?;
            cmd(
                "sketch.line",
                json!({
                    "points": [
                        [0.0, 0.0],
                        [b_len, 0.0],
                        [b_len, blade_h],
                        [0.0, blade_h],
                    ],
                    "closed": true,
                }),
            )?;
            cmd(
                "solid.extrude",
                json!({
                    "sketch": sk,
                    "distance": blade_t,
                    "start_offset": -blade_t * 0.5,
                    "direction": "positive",
                    "operation": "new",
                    "body_name": seed_b,
                }),
            )?;
            tools.push(seed_b.clone());
            if let Ok(pat) = cmd(
                "solid.pattern.circular",
                json!({
                    "bodies": [seed_b],
                    "axis": { "origin": center, "dir": axis },
                    "count": 6,
                    "angle": "360 deg",
                    "body_name_template": format!("{prefix}_tb_{stage_idx}_{{i}}"),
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
        "frame" | "anchor" => {
            // 框式 / 锚式搅拌器：底横梁 + 两侧立臂 (+ 框式顶横梁)
            let strip_w = (sel.impeller_diam_mm * 0.075).clamp(36.0, 110.0);
            let arm_h = (sel.impeller_diam_mm * sel.impeller.blade_height_ratio).clamp(240.0, 1400.0);
            let sk = format!("Sk_{prefix}_frm_{stage_idx}");
            let b_name = format!("{prefix}_frm_{stage_idx}");
            cmd(
                "sketch.create",
                json!({
                    "plane": { "origin": center, "x_dir": u_vec, "y_dir": axis },
                    "name": sk,
                }),
            )?;
            let pts = if sel.impeller.code == "frame" {
                // 封闭回字框外轮廓（底部在 y=0，向上延伸 arm_h）
                vec![
                    [-imp_r, -strip_w * 0.5],
                    [imp_r, -strip_w * 0.5],
                    [imp_r, arm_h],
                    [imp_r - strip_w, arm_h],
                    [imp_r - strip_w, strip_w * 0.5],
                    [-imp_r + strip_w, strip_w * 0.5],
                    [-imp_r + strip_w, arm_h],
                    [-imp_r, arm_h],
                ]
            } else {
                // 锚式 U 型外轮廓
                vec![
                    [-imp_r, -strip_w * 0.5],
                    [imp_r, -strip_w * 0.5],
                    [imp_r, arm_h],
                    [imp_r - strip_w, arm_h],
                    [imp_r - strip_w, strip_w * 0.5],
                    [-imp_r + strip_w, strip_w * 0.5],
                    [-imp_r + strip_w, arm_h],
                    [-imp_r, arm_h],
                ]
            };
            cmd("sketch.line", json!({ "points": pts, "closed": true }))?;
            cmd(
                "solid.extrude",
                json!({
                    "sketch": sk,
                    "distance": blade_t,
                    "start_offset": -blade_t * 0.5,
                    "direction": "positive",
                    "operation": "new",
                    "body_name": b_name,
                }),
            )?;
            tools.push(b_name);
            if sel.impeller.code == "frame" {
                // 框式顶部封闭横梁
                let sk_top = format!("Sk_{prefix}_frmt_{stage_idx}");
                let b_top = format!("{prefix}_frmt_{stage_idx}");
                cmd(
                    "sketch.create",
                    json!({
                        "plane": { "origin": pt_along(center, axis, arm_h - strip_w * 0.5), "x_dir": u_vec, "y_dir": axis },
                        "name": sk_top,
                    }),
                )?;
                cmd(
                    "sketch.line",
                    json!({
                        "points": [
                            [-imp_r, -strip_w * 0.5],
                            [imp_r, -strip_w * 0.5],
                            [imp_r, strip_w * 0.5],
                            [-imp_r, strip_w * 0.5],
                        ],
                        "closed": true,
                    }),
                )?;
                cmd(
                    "solid.extrude",
                    json!({
                        "sketch": sk_top,
                        "distance": blade_t,
                        "start_offset": -blade_t * 0.5,
                        "direction": "positive",
                        "operation": "new",
                        "body_name": b_top,
                    }),
                )?;
                tools.push(b_top);
            }
        }
        _ => {
            // 桨式（2 叶）/ 推进式（3 叶）
            let count = sel.impeller.blade_count.max(2);
            let seed_b = format!("{prefix}_bl_{stage_idx}_0");
            let sk = format!("Sk_{prefix}_bl_{stage_idx}");
            let b_len = (imp_r - hub_r * 0.6).max(40.0);
            let b_ori = pt_comb(center, u_vec, hub_r * 0.6, axis, -blade_h * 0.5);
            cmd(
                "sketch.create",
                json!({
                    "plane": { "origin": b_ori, "x_dir": u_vec, "y_dir": axis },
                    "name": sk,
                }),
            )?;
            let pts = if sel.impeller.code == "propeller" {
                // 推进式水滴梯形宽叶
                vec![
                    [0.0, blade_h * 0.18],
                    [b_len * 0.72, 0.0],
                    [b_len, blade_h * 0.22],
                    [b_len, blade_h * 0.78],
                    [b_len * 0.72, blade_h],
                    [0.0, blade_h * 0.82],
                ]
            } else {
                vec![
                    [0.0, 0.0],
                    [b_len, 0.0],
                    [b_len, blade_h],
                    [0.0, blade_h],
                ]
            };
            cmd("sketch.line", json!({ "points": pts, "closed": true }))?;
            cmd(
                "solid.extrude",
                json!({
                    "sketch": sk,
                    "distance": blade_t,
                    "start_offset": -blade_t * 0.5,
                    "direction": "positive",
                    "operation": "new",
                    "body_name": seed_b,
                }),
            )?;
            tools.push(seed_b.clone());
            if count > 1 {
                if let Ok(pat) = cmd(
                    "solid.pattern.circular",
                    json!({
                        "bodies": [seed_b],
                        "axis": { "origin": center, "dir": axis },
                        "count": count,
                        "angle": "360 deg",
                        "body_name_template": format!("{prefix}_bl_{stage_idx}_{{i}}"),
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
        }
    }
    let _ = v_vec;
    Ok(())
}

pub fn insert(raw: &Value) -> Result<Value, PluginError> {
    let input: AgitatorInput = serde_json::from_value(raw.clone())
        .map_err(|e| invalid("input", format!("参数解析失败：{e}")))?;

    let power_kw = input.motor_power_kw.unwrap_or(5.5);
    if !(0.55..=110.0).contains(&power_kw) {
        return Err(invalid("motor_power_kw", "电机功率需在 0.55 ~ 110 kW 之间"));
    }
    let speed_rpm = input.speed_rpm.unwrap_or(85.0);
    if !(10.0..=1500.0).contains(&speed_rpm) {
        return Err(invalid("speed_rpm", "搅拌转速需在 10 ~ 1500 rpm 之间"));
    }
    let stages = input.impeller_stages.unwrap_or(2);
    if !(1..=4).contains(&stages) {
        return Err(invalid("impeller_stages", "搅拌桨层数需在 1 ~ 4 层之间"));
    }

    let mut doc = store::open(input.if_revision)?;
    let (parent, _) = resolve_parent(
        &doc,
        &input.parent_id,
        &[
            "elliptical_head",
            "dished_head",
            "spherical_head",
            "flat_head",
            "shell",
        ],
        "搅拌器须安装在封头或筒节（elliptical_head/dished_head/spherical_head/flat_head/shell）上",
    )?;

    let orientation = doc
        .assembly()
        .map(|a| a.orientation.clone())
        .unwrap_or_else(|| "vertical".to_string());
    let is_vertical = orientation.eq_ignore_ascii_case("vertical");
    let vessel_di = parent.di_mm;
    let total_vessel_len: f64 = doc
        .assembly()
        .map(|a| {
            crate::topology::layout(&a.main_components)
                .map(|slots| slots.last().map(|s| s.end_mm()).unwrap_or(2000.0))
                .unwrap_or(2000.0)
        })
        .unwrap_or(2000.0);

    // 确定安装基准点与外伸方向（规范 +X 坐标系，立式容器由 reconcile 自动绕 Y 旋转 -90° 变为 +Z 竖直向上）
    let (mount_origin, out_dir, avail_depth_mm) = if parent.kind == "shell" {
        if is_vertical {
            (
                [parent.slot.end_mm(), 0.0, 0.0],
                [1.0, 0.0, 0.0],
                total_vessel_len,
            )
        } else {
            let x_pos = input
                .axial_pos_mm
                .map(|off| parent.slot.start_mm + off)
                .unwrap_or(parent.slot.start_mm + parent.slot.length_mm * 0.5);
            let r_out = vessel_di * 0.5 + parent.thickness_mm;
            ([x_pos, r_out, 0.0], [0.0, 1.0, 0.0], vessel_di)
        }
    } else {
        let dir_neg = doc
            .assembly()
            .and_then(|a| a.main_components.iter().find(|c| c.id == input.parent_id))
            .and_then(|c| c.params.get("direction").and_then(|v| v.as_str()))
            .map(|d| d.trim().eq_ignore_ascii_case("-X"))
            .unwrap_or(false);
        if dir_neg {
            ([parent.slot.start_mm, 0.0, 0.0], [-1.0, 0.0, 0.0], total_vessel_len)
        } else {
            ([parent.slot.end_mm(), 0.0, 0.0], [1.0, 0.0, 0.0], total_vessel_len)
        }
    };
    let in_dir = [-out_dir[0], -out_dir[1], -out_dir[2]];
    let (u_vec, v_vec) = ortho_basis(out_dir);

    let bottom_clear = input.bottom_clearance_mm.unwrap_or((vessel_di * 0.15).clamp(150.0, 400.0));
    let nozzle_h = input.nozzle_height_mm.unwrap_or(200.0).clamp(80.0, 600.0);
    let shaft_len = input
        .shaft_length_mm
        .filter(|&l| l >= 300.0)
        .unwrap_or_else(|| (avail_depth_mm - bottom_clear + nozzle_h + 250.0).clamp(600.0, 12000.0));

    let wetted_grade = input.material.as_deref().unwrap_or("S30408");
    let wetted_host_mat = catalog::host_material(wetted_grade)?;
    let rho_wetted = crate::standards::data::materials_data::lookup_material(wetted_grade)
        .map(|m| m.density_kg_m3)
        .unwrap_or(7930.0);
    let drive_host_mat = catalog::host_material("Q235B").unwrap_or(wetted_host_mat);

    let sel = select_agitator_drive(
        input.motor_series.as_deref().unwrap_or("YE3"),
        power_kw,
        input.reducer_series.as_deref().unwrap_or("BLD"),
        speed_rpm,
        input.frame_type.as_deref().unwrap_or("DJ"),
        input.seal_type.as_deref().unwrap_or("single_mech"),
        input.impeller_type.as_deref().unwrap_or("paddle"),
        stages,
        vessel_di,
        input.shaft_diam_mm,
        shaft_len,
        input.impeller_diam_mm,
        rho_wetted,
    );

    let id = doc.next_id("agitator");
    control::progress(
        0.2,
        &format!(
            "创建搅拌器总成 {id}：{} {:.1}kW + {} + {}",
            sel.motor_model, sel.motor.power_kw, sel.reducer.model, sel.frame_model
        ),
    );
    let (_comp_id, comp_name, body) = create_component(&format!(
        "AGITATOR_{}_{:.0}kW",
        sel.motor_series, sel.motor.power_kw
    ))?;
    let preview = store::is_preview();

    // 1. 接液主体（搅拌轴 + 多层桨叶）作为主实体 `body`
    let shaft_r = sel.shaft_diam_mm * 0.5;
    let shaft_top = pt_along(mount_origin, out_dir, nozzle_h + sel.base_flange_thk_mm + sel.seal.height_mm + sel.coupling_height_mm * 0.5);
    add_cyl(&body, shaft_top, in_dir, shaft_r, sel.shaft_length_mm)?;

    let mut wetted_tools: Vec<String> = Vec::new();
    let shaft_bot_depth = (sel.shaft_length_mm - nozzle_h - sel.base_flange_thk_mm - sel.seal.height_mm - sel.coupling_height_mm * 0.5).max(300.0);
    let lowest_stage_depth = (shaft_bot_depth - 80.0).max(200.0);
    let stage_span = (shaft_bot_depth * 0.55).clamp(250.0, 1800.0);

    for s_idx in 0..sel.impeller_stages {
        let depth = if sel.impeller_stages == 1 {
            lowest_stage_depth
        } else {
            let frac = (s_idx as f64) / ((sel.impeller_stages - 1) as f64);
            (lowest_stage_depth - frac * stage_span).max(180.0)
        };
        let stage_c = pt_along(mount_origin, in_dir, depth);
        build_impeller_stage(&body, s_idx, stage_c, out_dir, u_vec, v_vec, &sel, &mut wetted_tools)?;
    }

    if !wetted_tools.is_empty() {
        let _ = cmd(
            "solid.combine",
            json!({
                "target": body,
                "tools": wetted_tools,
                "operation": "join",
                "touching": "one_body",
                "keep_tools": false,
            }),
        );
    }

    // 2. 顶部传动总成（安装接管 + 安装底盖 + 机械密封 + 联轴器 + 灯笼机架 + 减速机 + 电机）合并为独立传动实体
    let drive_body = format!("{body}_drive");
    let mut drive_tools: Vec<String> = Vec::new();
    let mut z = 0.0;

    // 2a. 搅拌口安装短管 + HG/T 21565-1995 安装底盖法兰
    let mount_pipe_r = (sel.frame.mounting_dn_mm * 0.5 + 8.0).max(sel.seal_od_mm * 0.55);
    add_cyl(&drive_body, pt_along(mount_origin, out_dir, -20.0), out_dir, mount_pipe_r, nozzle_h + 20.0)?;
    z += nozzle_h;

    let base_flg_b = format!("{body}_baseflg");
    add_cyl(
        &base_flg_b,
        pt_along(mount_origin, out_dir, z),
        out_dir,
        sel.base_flange_od_mm * 0.5,
        sel.base_flange_thk_mm,
    )?;
    drive_tools.push(base_flg_b);
    z += sel.base_flange_thk_mm;

    // 2b. HG/T 2098-2011 轴封座（高度/外径为估算）
    let seal_b = format!("{body}_seal");
    add_cyl(
        &seal_b,
        pt_along(mount_origin, out_dir, z),
        out_dir,
        sel.seal_od_mm * 0.5,
        sel.seal.height_mm,
    )?;
    drive_tools.push(seal_b);

    // 2c. HG/T 21570-1995 D 型夹壳联轴器（位于机架内腔中段，尺寸/质量为估算）
    let cpl_b = format!("{body}_cpl");
    add_cyl(
        &cpl_b,
        pt_along(mount_origin, out_dir, z + sel.seal.height_mm * 0.85),
        out_dir,
        sel.coupling_od_mm * 0.5,
        sel.coupling_height_mm,
    )?;
    drive_tools.push(cpl_b);

    // 2d. HG/T 21566/21567-1995 DJ/SJ 灯笼机架（按轴径估算尺寸；下法兰 + 4 根立柱 + 上法兰）
    let frame_z0 = z;
    let flg_t = 22.0;
    let frame_bot_b = format!("{body}_fbot");
    add_cyl(
        &frame_bot_b,
        pt_along(mount_origin, out_dir, frame_z0),
        out_dir,
        sel.frame.base_od_mm * 0.5,
        flg_t,
    )?;
    drive_tools.push(frame_bot_b);

    let frame_top_b = format!("{body}_ftop");
    add_cyl(
        &frame_top_b,
        pt_along(mount_origin, out_dir, frame_z0 + sel.frame_height_mm - flg_t),
        out_dir,
        sel.frame.top_od_mm * 0.5,
        flg_t,
    )?;
    drive_tools.push(frame_top_b);

    let col_r = (sel.frame.base_od_mm * 0.055).clamp(12.0, 32.0);
    let col_ring_r = (sel.frame.top_od_mm * 0.5 - col_r - 6.0).max(sel.seal_od_mm * 0.5 + 16.0);
    let col_h = (sel.frame_height_mm - flg_t * 1.6).max(60.0);
    let col_seed = format!("{body}_fcol0");
    add_cyl(
        &col_seed,
        pt_comb(mount_origin, out_dir, frame_z0 + flg_t * 0.8, u_vec, col_ring_r),
        out_dir,
        col_r,
        col_h,
    )?;
    drive_tools.push(col_seed.clone());
    if let Ok(pat) = cmd(
        "solid.pattern.circular",
        json!({
            "bodies": [col_seed],
            "axis": { "origin": mount_origin, "dir": out_dir },
            "count": 4,
            "angle": "360 deg",
            "body_name_template": format!("{body}_fcol{{i}}"),
            "body_name_start": 1,
        }),
    ) {
        if let Some(arr) = pat.get("created_bodies").and_then(|v| v.as_array()) {
            for v in arr {
                if let Some(s) = v.as_str() {
                    drive_tools.push(s.to_string());
                }
            }
        }
    }
    z += sel.frame_height_mm;

    // 2e. 减速机（底法兰 + 减速机箱体 + 顶联接法兰）
    let red_flg_b = format!("{body}_rflg");
    add_cyl(
        &red_flg_b,
        pt_along(mount_origin, out_dir, z),
        out_dir,
        sel.reducer.flange_od_mm * 0.5,
        24.0,
    )?;
    drive_tools.push(red_flg_b);

    let red_body_b = format!("{body}_red");
    add_cyl(
        &red_body_b,
        pt_along(mount_origin, out_dir, z + 20.0),
        out_dir,
        sel.reducer.outer_diam_mm * 0.5,
        sel.reducer.height_mm - 20.0,
    )?;
    drive_tools.push(red_body_b);
    z += sel.reducer.height_mm;

    // 2f. 立式 B5 电动机（安装法兰 + 电机主壳 + 顶部风扇罩 + 侧向接线盒）
    let is_k_bevel = sel.reducer.series == "K";
    if is_k_bevel {
        // K 系列直角伞齿轮减速机：电机横向卧式挂装在减速机侧端
        let mot_ori = pt_comb(
            mount_origin,
            out_dir,
            z - sel.reducer.height_mm * 0.45,
            u_vec,
            sel.reducer.outer_diam_mm * 0.45,
        );
        let mot_flg_b = format!("{body}_mflg");
        add_cyl(&mot_flg_b, mot_ori, u_vec, sel.motor.flange_od_mm * 0.5, 22.0)?;
        drive_tools.push(mot_flg_b);

        let mot_b = format!("{body}_mot");
        add_cyl(
            &mot_b,
            pt_along(mot_ori, u_vec, 18.0),
            u_vec,
            sel.motor.outer_diam_mm * 0.5,
            sel.motor.body_length_mm,
        )?;
        drive_tools.push(mot_b);
    } else {
        // BLD / R 系列同轴立式安装：电机直立安装在减速机顶部
        let mot_flg_b = format!("{body}_mflg");
        add_cyl(
            &mot_flg_b,
            pt_along(mount_origin, out_dir, z),
            out_dir,
            sel.motor.flange_od_mm * 0.5,
            22.0,
        )?;
        drive_tools.push(mot_flg_b);

        let mot_b = format!("{body}_mot");
        add_cyl(
            &mot_b,
            pt_along(mount_origin, out_dir, z + 18.0),
            out_dir,
            sel.motor.outer_diam_mm * 0.5,
            sel.motor.body_length_mm * 0.78,
        )?;
        drive_tools.push(mot_b);

        // 顶部散热风罩
        let cowl_b = format!("{body}_cowl");
        add_cyl(
            &cowl_b,
            pt_along(mount_origin, out_dir, z + 18.0 + sel.motor.body_length_mm * 0.76),
            out_dir,
            sel.motor.outer_diam_mm * 0.44,
            sel.motor.body_length_mm * 0.24,
        )?;
        drive_tools.push(cowl_b);

        // 侧向隔爆/普通接线盒
        let jbox_b = format!("{body}_jbox");
        let jbox_r = (sel.motor.outer_diam_mm * 0.22).clamp(32.0, 90.0);
        add_cyl(
            &jbox_b,
            pt_comb(
                mount_origin,
                out_dir,
                z + sel.motor.body_length_mm * 0.42,
                u_vec,
                sel.motor.outer_diam_mm * 0.44,
            ),
            u_vec,
            jbox_r,
            jbox_r * 1.1,
        )?;
        drive_tools.push(jbox_b);
    }

    if !drive_tools.is_empty() {
        let _ = cmd(
            "solid.combine",
            json!({
                "target": drive_body,
                "tools": drive_tools,
                "operation": "join",
                "touching": "one_body",
                "keep_tools": false,
            }),
        );
    }

    if !preview {
        let _ = cmd(
            "material.assign",
            json!({ "bodies": [body], "material": wetted_host_mat }),
        );
        let _ = cmd(
            "material.assign",
            json!({ "bodies": [drive_body], "material": drive_host_mat }),
        );
    }

    let drive_total_height_mm = if is_k_bevel {
        z
    } else {
        z + 18.0 + sel.motor.body_length_mm
    };

    let mut params = Map::new();
    params.insert("standard".into(), json!("HG/T 20569-2013"));
    params.insert("motor_series".into(), json!(sel.motor_series));
    params.insert("motor_standard".into(), json!(sel.motor_standard));
    params.insert("motor_model".into(), json!(sel.motor_model));
    params.insert("motor_power_kw".into(), json!(sel.motor.power_kw));
    params.insert("motor_mass_kg".into(), json!(sel.motor_mass_kg));
    params.insert("reducer_series".into(), json!(sel.reducer.series));
    params.insert("reducer_standard".into(), json!(sel.reducer.standard));
    params.insert("reducer_model".into(), json!(sel.reducer.model));
    params.insert("reducer_mass_kg".into(), json!(sel.reducer.mass_kg));
    params.insert("speed_rpm".into(), json!(speed_rpm));
    params.insert("frame_type".into(), json!(sel.frame_type));
    params.insert("frame_standard".into(), json!(sel.frame_standard));
    params.insert("frame_model".into(), json!(sel.frame_model));
    params.insert("frame_mass_kg".into(), json!(sel.frame_mass_kg));
    params.insert("seal_type".into(), json!(sel.seal.code));
    params.insert("seal_standard".into(), json!(sel.seal.standard));
    params.insert("seal_label".into(), json!(sel.seal.label_cn));
    params.insert("seal_mass_kg".into(), json!(sel.seal_mass_kg));
    params.insert("base_flange_od_mm".into(), json!(sel.base_flange_od_mm));
    params.insert("base_flange_mass_kg".into(), json!(sel.base_flange_mass_kg));
    params.insert("coupling_model".into(), json!(sel.coupling_model));
    params.insert("coupling_mass_kg".into(), json!(sel.coupling_mass_kg));
    params.insert("impeller_type".into(), json!(sel.impeller.code));
    params.insert("impeller_label".into(), json!(sel.impeller.label_cn));
    params.insert("impeller_stages".into(), json!(sel.impeller_stages));
    params.insert("impeller_diam_mm".into(), json!(sel.impeller_diam_mm));
    params.insert("shaft_diam_mm".into(), json!(sel.shaft_diam_mm));
    params.insert("shaft_length_mm".into(), json!(sel.shaft_length_mm));
    params.insert("bottom_clearance_mm".into(), json!(bottom_clear));
    params.insert("nozzle_height_mm".into(), json!(nozzle_h));
    params.insert("drive_total_height_mm".into(), json!(drive_total_height_mm.round()));
    params.insert("shaft_impeller_mass_kg".into(), json!(sel.shaft_impeller_mass_kg));
    params.insert("total_mass_kg".into(), json!(sel.total_mass_kg));
    params.insert("material".into(), json!(wetted_grade));
    params.insert("body".into(), json!(body));
    params.insert("component_name".into(), json!(comp_name));
    append_sub_bodies(&mut params, [drive_body]);

    doc.assembly_mut().attachments.push(Attachment {
        id: id.clone(),
        kind: "agitator".into(),
        parent_id: Some(input.parent_id.clone()),
        component: Some(comp_name.clone()),
        params,
        extra: Map::new(),
    });

    let (revision, _) = store::commit_or_preview(&mut doc)?;
    Ok(json!({
        "ok": true,
        "preview": preview,
        "kind": "agitator",
        "id": id,
        "parent_id": input.parent_id,
        "component": comp_name,
        "body": body,
        "motor_model": sel.motor_model,
        "motor_power_kw": sel.motor.power_kw,
        "reducer_model": sel.reducer.model,
        "frame_model": sel.frame_model,
        "seal_type": sel.seal.code,
        "impeller_type": sel.impeller.code,
        "impeller_diam_mm": sel.impeller_diam_mm,
        "shaft_diam_mm": sel.shaft_diam_mm,
        "drive_total_height_mm": drive_total_height_mm.round(),
        "total_mass_kg": sel.total_mass_kg,
        "data_revision": revision,
    }))
}
