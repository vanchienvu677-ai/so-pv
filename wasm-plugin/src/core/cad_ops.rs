//! 宿主 CAD 高层建模原语、子操作回滚与调用预算（SolidCraft 256 host_calls 约束）。

use crate::core::context::{self, RollbackResources};
use crate::craft::plugin::types::PluginError;
use crate::error::{failed, invalid};
use crate::schema::MainComponent;
use crate::store::{self, cmd};
use crate::topology;
use serde_json::{json, Value};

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
    // 批量事务内只克隆内存里的类型化文档，不触发 storage.get / JSON 往返。
    let before = store::snapshot()?;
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
        store::restore_snapshot(before)?;
    }
    Ok(result)
}

/// 将内部英文实体前缀映射为与 BOM 明细表口径一致的中文展示名；
/// 未知测试前缀（如单元测试 `"FIRST"`）返回 `None` 以保留原样。
pub(crate) fn chinese_component_tag(tag: &str) -> Option<String> {
    if let Some(rest) = tag.strip_prefix("SHELL_") {
        return Some(format!("筒节_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("HEAD_EHA_") {
        return Some(format!("椭圆封头_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("HEAD_EHS_") {
        return Some(format!("半球形封头_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("HEAD_THA_") {
        return Some(format!("碟形封头_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("HEAD_FLAT_") {
        return Some(format!("平盖封头_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("CONE_") {
        return Some(format!("锥段_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("SADDLE_") {
        return Some(format!("鞍式支座_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("NOZZLE_") {
        return Some(format!("接管_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("MANHOLE_") {
        return Some(format!("人孔_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("REPAD_") {
        return Some(format!("补强圈_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("STIFF_") {
        return Some(format!("外压加强圈_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("VFLANGE_") {
        return Some(format!("容器设备法兰_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("TUBE_BUNDLE_") {
        return Some(format!("换热器管束_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("COIL_internal_") {
        return Some(format!("内加热盘管_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("COIL_external_") {
        return Some(format!("外加热盘管_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("COIL_") {
        return Some(format!("加热盘管_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("LINING_") {
        return Some(format!("防腐衬里_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("DEMISTER_") {
        return Some(format!("丝网除沫器_{rest}"));
    }
    if tag == "IMPINGEMENT_PLATE" {
        return Some("防冲板".to_string());
    }
    if tag == "VORTEX_BREAKER" {
        return Some("防涡板".to_string());
    }
    if let Some(rest) = tag.strip_prefix("PACKING_GRID_") {
        return Some(format!("填料格栅_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("INSUL_RING_") {
        return Some(format!("保温支撑圈_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("TRAY_RING_") {
        return Some(format!("塔板支承圈_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("LIQ_DIST_") {
        return Some(format!("液体分布器_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("LIQ_COLL_") {
        return Some(format!("液体收集器_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("LEG_") {
        return Some(format!("腿式支座_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("BRACKET_") {
        return Some(format!("支承式支座_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("RIGID_RING_") {
        return Some(format!("刚性环支座_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("SKIRT_") {
        return Some(format!("裙式支座_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("EAR_") {
        return Some(format!("耳式支座_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("LUG_") {
        return Some(format!("吊耳_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("TEE_") {
        return Some(format!("对焊等径三通_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("REDUCER_") {
        return Some(format!("对焊同心异径管_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("PIPE_CAP_") {
        return Some(format!("钢制对焊管帽_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("SPEC_BLIND_") {
        return Some(format!("8字盲板_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("STEEL_") {
        return Some(format!("热轧型钢_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("SAFETY_VALVE_") {
        return Some(format!("弹簧安全阀_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("BREATHER_VALVE_") {
        return Some(format!("呼吸阀_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("BREATHER_") {
        return Some(format!("呼吸阀_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("FLAME_ARRESTOR_") {
        return Some(format!("阻火器_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("ARRESTOR_") {
        return Some(format!("阻火器_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("FLAME_") {
        return Some(format!("阻火器_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("RUPTURE_DISC_") {
        return Some(format!("爆破片安全装置_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("ELBOW_90_") {
        return Some(format!("90度对焊弯头_{rest}"));
    }
    if tag == "NAMEPLATE" {
        return Some("铭牌及支架".to_string());
    }
    if let Some(rest) = tag.strip_prefix("SIGHT_GLASS_") {
        return Some(format!("带颈视镜_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("LEVEL_GAUGE_") {
        return Some(format!("液位计_{rest}"));
    }
    if tag == "EARTHING_LUG" {
        return Some("接地耳".to_string());
    }
    if let Some(rest) = tag.strip_prefix("PLATFORM_") {
        return Some(format!("操作平台_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("LADDER_") {
        return Some(format!("钢直梯_{rest}"));
    }
    if let Some(rest) = tag.strip_prefix("AGITATOR_") {
        return Some(format!("搅拌器总成_{rest}"));
    }
    None
}

/// 清洗组件与实体展示名：保留中文、字母、数字、`_`、`-`、`.`，将空白与路径分隔符等控制字符替换为 `_`。
fn sanitize_display_tag(tag: &str) -> String {
    let mut out = String::with_capacity(tag.len());
    for ch in tag.chars() {
        if ch.is_alphanumeric() || ch == '_' || ch == '-' || ch == '.' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    while out.contains("__") {
        out = out.replace("__", "_");
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "构件".to_string()
    } else {
        trimmed.to_string()
    }
}

/// 将常见英文紧固件/特征前缀映射为中文展示名。
pub(crate) fn cn_feature_prefix(prefix: &str) -> String {
    let p = prefix.trim();
    match p {
        "bolt" | "bolts" => "螺栓".into(),
        "stud" | "studs" => "螺柱".into(),
        "vfst" => "设备法兰".into(),
        "mhst" => "人孔".into(),
        "blst" => "盲板".into(),
        "svin" => "安全阀入口".into(),
        "svmid" => "安全阀中法兰".into(),
        "svout" => "安全阀出口".into(),
        "amid" => "阻火器中法兰".into(),
        "rd" => "爆破片".into(),
        "rdbot" => "爆破片下法兰".into(),
        "rdtop" => "爆破片上法兰".into(),
        "sgst" => "视镜".into(),
        "sgcover" => "视镜压盖".into(),
        "sgbase" => "视镜法兰".into(),
        "m10" => "接地螺栓".into(),
        "rf_out" => "出口突面".into(),
        "rf_top" => "上法兰突面".into(),
        "lg1" => "下法兰".into(),
        "lg2" => "上法兰".into(),
        "tr" => "顶部扶手".into(),
        "mr" => "中间横杆".into(),
        "sidegrip" => "椭圆侧拉手".into(),
        "archgrip" => "侧拉手".into(),
        "grip" => "拉手".into(),
        "vdav" => "垂直吊臂".into(),
        "hdav" => "水平吊臂".into(),
        "flg_tg_groove" => "法兰榫槽".into(),
        "cov_mfm" => "盖凹凸面".into(),
        "cov_tg_tongue" => "盖凸榫".into(),
        "cov_rf" => "盖突面".into(),
        "bl_rf" => "盲板突面".into(),
        "vf_rf" => "突面".into(),
        "vf_m" => "凸面".into(),
        "vf_fm" => "凹面".into(),
        "vf_t" => "榫面".into(),
        "vf_tg" => "槽面".into(),
        "vfgsk" => "垫片".into(),
        "fh_m" => "平盖凸面".into(),
        "fh_fm" => "平盖凹面".into(),
        "fh_t" => "平盖榫面".into(),
        "in" => "入口".into(),
        "out" => "出口".into(),
        "mid" => "中法兰".into(),
        "top" => "顶部".into(),
        "bot" | "bottom" => "底部".into(),
        "flange" | "flg" => "法兰".into(),
        "cover" | "cov" => "盖板".into(),
        "gsk" | "gasket" => "垫片".into(),
        "gus" | "gusset" => "筋板".into(),
        "base" => "底板".into(),
        "ring" => "环板".into(),
        "ear" => "支耳".into(),
        "blind" => "盲板".into(),
        _ => sanitize_display_tag(p),
    }
}

fn create_component_inner(
    name_prefix: String,
    body_prefix: String,
) -> Result<(u64, String, String), PluginError> {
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
    let full_name = format!("{name_prefix}{id}");
    let body = format!("{body_prefix}{id}");
    cmd("component.rename", json!({ "component": id, "name": full_name }))?;
    Ok((id, full_name, body))
}

/// 创建组件：模型树展示名与主实体名均采用中文（`display_name_{id}` / `display_name_实体_{id}`）；
/// SolidCraft 内核与 STEP 导出（ISO 10303-21 `\X2\...\X0\`）已实测原生支持中文实体名。
pub(crate) fn create_component_named(
    _body_tag: &str,
    display_name: &str,
) -> Result<(u64, String, String), PluginError> {
    let safe_cn = sanitize_display_tag(display_name);
    create_component_inner(format!("{safe_cn}_"), format!("{safe_cn}_实体_"))
}

pub(crate) fn create_component(tag: &str) -> Result<(u64, String, String), PluginError> {
    match chinese_component_tag(tag) {
        Some(cn) => create_component_named(tag, &cn),
        None => create_component_inner(format!("{tag}_c"), format!("{tag}_Body_")),
    }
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
    let seed_name = format!("{}_螺栓孔0", cn_feature_prefix(feat_prefix));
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
        let feat_ref = extract_feature_ref(&res, &seed_name);
        cmd(
            "solid.pattern.circular",
            json!({
                "features": [feat_ref],
                "axis": { "origin": axis_origin, "dir": axis_dir },
                "count": bolt_count,
                "angle": "360 deg",
            }),
        )?;
    }
    Ok(())
}

/// 从 `solid.extrude` / `solid.revolve` 等多轮廓建模返回值中收集全部新建实体名（保序去重）。
/// 优先读取 `body`，再追加 `created_bodies` 数组中的全部非空名称；若仍为空则返回 `fallback`。
pub(crate) fn collect_created_bodies(reply: &Value, fallback: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |s: &str| {
        let trimmed = s.trim();
        if !trimmed.is_empty() && !out.iter().any(|existing| existing == trimmed) {
            out.push(trimmed.to_string());
        }
    };
    if let Some(body) = reply.get("body").and_then(Value::as_str) {
        push(body);
    }
    if let Some(arr) = reply.get("created_bodies").and_then(Value::as_array) {
        for item in arr {
            if let Some(s) = item.as_str() {
                push(s);
            }
        }
    }
    if out.is_empty() && !fallback.trim().is_empty() {
        out.push(fallback.trim().to_string());
    }
    out
}

/// 从建模命令返回值中提取用于 `solid.pattern.circular` 等特征引用的标识。
/// 优先读取 `feature`（兼容 SolidCraft 返回的无符号整数 ID 转文本及非空字符串），
/// 避免数字 ID 短路跳过 `name` 而回退到可能重名的特征名（参见 solidcraft#15958）；
/// 缺失或为空时再读取 `name`，最后回退到 `fallback`。
pub(crate) fn extract_feature_ref(reply: &Value, fallback: &str) -> String {
    if let Some(feat) = reply.get("feature") {
        if let Some(id) = feat.as_u64() {
            return id.to_string();
        }
        if let Some(s) = feat.as_str().map(str::trim).filter(|s| !s.is_empty()) {
            return s.to_string();
        }
    }
    reply
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback)
        .to_string()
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
        // 注：GB/T 6170-2015 最大规格仅至 M64；M68 系参照 DIN 934 / JIS B 1181 / NB/T 47027 外推，仅作三维建模与干涉校核用
        65..=68 => (100.0, 54.0),
        _ => (bolt_dia_mm * 1.5, (bolt_dia_mm * 0.85).clamp(10.0, 72.0)),
    }
}

/// 根据螺栓公称直径（mm）返回 GB/T 6170 六角螺母外接圆半径（`e/2 = (s/2) / cos(30°)`）。
pub(crate) fn hex_nut_outer_radius_mm(bolt_dia_mm: f64) -> f64 {
    let (nut_s, _) = hex_nut_dims_mm(bolt_dia_mm);
    (nut_s * 0.5) / 0.866_025_4
}

/// 螺栓圆内侧扣除六角螺母外接圆与扳手操作净距 `wrench_clear_mm` 后的最大安全可用半径。
pub(crate) fn clear_radius_inside_bolt_circle(
    bolt_circle_mm: f64,
    bolt_dia_mm: f64,
    wrench_clear_mm: f64,
) -> f64 {
    (bolt_circle_mm * 0.5 - hex_nut_outer_radius_mm(bolt_dia_mm) - wrench_clear_mm).max(0.0)
}

/// 计算盖面 U 形把手在不侵入螺栓圆螺母与扳手操作空间前提下的安全中心偏心距（mm）。
/// 保证两根支腿外缘斜距 `sqrt(r^2 + (bar_len/2)^2) + leg_r <= bcd/2 - nut_outer_r - wrench_clear`。
pub(crate) fn safe_u_handle_center_offset(
    desired_offset_mm: f64,
    bar_len_mm: f64,
    leg_r_mm: f64,
    bolt_circle_mm: f64,
    bolt_dia_mm: f64,
    wrench_clear_mm: f64,
) -> f64 {
    if bolt_circle_mm <= 1.0 {
        return desired_offset_mm.max(0.0);
    }
    let r_clear =
        (clear_radius_inside_bolt_circle(bolt_circle_mm, bolt_dia_mm, wrench_clear_mm) - leg_r_mm)
            .max(0.0);
    let half_bar = bar_len_mm * 0.5;
    let max_offset = (r_clear * r_clear - half_bar * half_bar).max(0.0).sqrt();
    desired_offset_mm.max(0.0).min(max_offset)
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
        40..=42 => (78.0, 8.0),
        43..=45 => (85.0, 8.0),
        46..=48 => (92.0, 8.0),
        49..=52 => (98.0, 8.0),
        _ => (bolt_dia_mm * 1.9, (bolt_dia_mm * 0.16).clamp(3.0, 10.0)),
    }
}

/// 根据螺纹公称直径（mm）查 GB/T 196-2003 普通螺纹标准粗牙螺距 P（mm）。
pub(crate) fn metric_thread_pitch_mm(bolt_dia_mm: f64) -> f64 {
    let dia = bolt_dia_mm.round() as u32;
    match dia {
        0..=8 => 1.25,
        9..=10 => 1.5,
        11..=12 => 1.75,
        13..=14 => 2.0,
        15..=16 => 2.0,
        17..=18 => 2.5,
        19..=20 => 2.5,
        21..=22 => 2.5,
        23..=24 => 3.0,
        25..=27 => 3.0,
        28..=30 => 3.5,
        31..=33 => 3.5,
        34..=36 => 4.0,
        37..=39 => 4.0,
        40..=42 => 4.5,
        43..=45 => 4.5,
        46..=48 => 5.0,
        49..=52 => 5.0,
        53..=56 => 5.5,
        57..=60 => 5.5,
        61..=64 => 6.0,
        65..=68 => 6.0,
        _ => (bolt_dia_mm * 0.1).clamp(1.25, 6.0),
    }
}

/// 计算将本地 `+X` 轴旋转对齐到目标轴向 `axis` 的右手轴角 `(rot_axis, angle_deg)`。
pub(crate) fn align_x_rotation(axis: [f64; 3]) -> Option<([f64; 3], f64)> {
    let len = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
    if len <= 1e-12 {
        return None;
    }
    let a = [axis[0] / len, axis[1] / len, axis[2] / len];
    let dot = a[0].clamp(-1.0, 1.0);
    if dot > 1.0 - 1e-9 {
        return None;
    }
    if dot < -1.0 + 1e-9 {
        return Some(([0.0, 0.0, 1.0], 180.0));
    }
    let cross = [0.0, -a[2], a[1]];
    let c_len = (cross[1] * cross[1] + cross[2] * cross[2]).sqrt().max(1e-12);
    Some((
        [0.0, cross[1] / c_len, cross[2] / c_len],
        dot.acos().to_degrees(),
    ))
}

/// 生成沿本地 `+X` 轴（`[0, stud_len]`）的真实标准外螺纹螺柱 `XY` 平面回转母线轮廓：
/// - 两端严格按 GB/T 901 / NB/T 47027 做 45° 端部倒角；
/// - 外露螺纹段按 GB/T 192-2003 / GB/T 196-2003 标准 60° 牙型（牙顶平宽 `P/8`、牙底平宽 `P/4`、牙高 `0.54127·P`）逐牙建模；
/// - 被双法兰与螺母完全夹紧的内部光杆段保留公称大径圆柱，螺纹自然旋入两侧螺母端面 1.5 牙，兼顾真实外观与 B-Rep 面数性能。
#[cfg(test)]
pub(crate) fn stud_meridian_profile_xy(
    bolt_dia_mm: f64,
    stud_len: f64,
    nut_rel_offsets: &[f64],
    nut_h: f64,
) -> Vec<[f64; 2]> {
    stud_meridian_profile_xy_with_limit(bolt_dia_mm, stud_len, nut_rel_offsets, nut_h, 16)
}

/// 生成沿本地 `+X` 轴（`[0, stud_len]`）的真实标准外螺纹螺柱 `XY` 平面回转母线轮廓，
/// 允许按单法兰螺栓总数限制每端外露最大牙数 `max_teeth_per_side`，兼顾真实 60° 牙型与大法兰 B-Rep 性能。
pub(crate) fn stud_meridian_profile_xy_with_limit(
    bolt_dia_mm: f64,
    stud_len: f64,
    nut_rel_offsets: &[f64],
    nut_h: f64,
    max_teeth_per_side: usize,
) -> Vec<[f64; 2]> {
    let r_max = (bolt_dia_mm * 0.5).max(3.0);
    let p = metric_thread_pitch_mm(bolt_dia_mm);
    // GB/T 192-2003 60° 基本牙型：H = √3/2·P，削平牙顶 H/8、牙底 H/4，牙高 = 5/8·H = 0.5412659·P
    let thread_depth = 0.541_265_877 * p;
    let r_min = (r_max - thread_depth).max(r_max * 0.55);
    let r_end = (r_min - 0.15 * p).max(1.0);
    let chamfer = (r_max - r_end).min(0.85 * p).min(stud_len * 0.15).max(0.2);

    let x_lo = chamfer + 0.15 * p;
    let x_hi = stud_len - chamfer - 0.15 * p;

    // 计算需要刻牙的轴向区间（最多两段，按 max_teeth_per_side 控制单端牙数防止大法兰面数爆炸）
    let max_span = (max_teeth_per_side.max(2) as f64) * p;
    let mut intervals: Vec<(f64, f64)> = Vec::new();
    if x_hi - x_lo >= p {
        if nut_rel_offsets.len() >= 2 {
            let n_min = nut_rel_offsets
                .iter()
                .copied()
                .fold(f64::INFINITY, f64::min);
            let n_max = nut_rel_offsets
                .iter()
                .copied()
                .fold(f64::NEG_INFINITY, f64::max);
            let clamp_lo = (n_min + 1.5 * p).clamp(x_lo, x_hi);
            let clamp_hi = (n_max + nut_h - 1.5 * p).clamp(x_lo, x_hi);
            if clamp_hi - clamp_lo > p {
                let left_end = clamp_lo.min(x_lo + max_span);
                if left_end - x_lo >= p {
                    intervals.push((x_lo, left_end));
                }
                let right_start = clamp_hi.max(x_hi - max_span);
                if x_hi - right_start >= p {
                    intervals.push((right_start, x_hi));
                }
            } else {
                let len = x_hi - x_lo;
                if len <= 2.0 * max_span {
                    intervals.push((x_lo, x_hi));
                } else {
                    intervals.push((x_lo, x_lo + max_span));
                    intervals.push((x_hi - max_span, x_hi));
                }
            }
        } else {
            let len = x_hi - x_lo;
            if len <= 2.0 * max_span {
                intervals.push((x_lo, x_hi));
            } else {
                intervals.push((x_lo, x_lo + max_span));
                intervals.push((x_hi - max_span, x_hi));
            }
        }
    }

    let mut pts: Vec<[f64; 2]> = Vec::with_capacity(64);
    let push_pt = |pts: &mut Vec<[f64; 2]>, x: f64, y: f64| {
        if let Some(last) = pts.last() {
            if (last[0] - x).abs() + (last[1] - y).abs() < 1e-6 {
                return;
            }
        }
        pts.push([x, y]);
    };

    // 左端 45° 倒角
    push_pt(&mut pts, 0.0, 0.0);
    push_pt(&mut pts, 0.0, r_end);
    push_pt(&mut pts, chamfer, r_max);

    // 逐段刻出标准 ISO 60° 梯形牙型（每个螺距：P/8 牙底 + 5/16·P 上升 60° 牙侧 + P/8 牙顶 + 5/16·P 下降 60° 牙侧 + P/8 牙底）
    for (iv_idx, &(a, b)) in intervals.iter().enumerate() {
        let n_teeth = ((b - a) / p).floor() as usize;
        if n_teeth == 0 {
            continue;
        }
        let start_x = if iv_idx == 1 || (intervals.len() == 1 && a > x_lo + 1e-3) {
            b - (n_teeth as f64) * p
        } else {
            a
        };
        push_pt(&mut pts, start_x, r_max);
        for k in 0..n_teeth {
            let x0 = start_x + (k as f64) * p;
            let x_r1 = x0 + 0.125 * p;
            let x_c0 = x_r1 + 0.3125 * p;
            let x_c1 = x_c0 + 0.125 * p;
            let x_r2 = x_c1 + 0.3125 * p;
            let x_end = x0 + p;
            push_pt(&mut pts, x0, r_min);
            push_pt(&mut pts, x_r1, r_min);
            push_pt(&mut pts, x_c0, r_max);
            push_pt(&mut pts, x_c1, r_max);
            push_pt(&mut pts, x_r2, r_min);
            push_pt(&mut pts, x_end, r_min);
        }
        let end_x = start_x + (n_teeth as f64) * p;
        push_pt(&mut pts, (end_x + 0.1 * p).min(stud_len - chamfer), r_max);
    }

    // 右端 45° 倒角与回转轴闭合
    push_pt(&mut pts, stud_len - chamfer, r_max);
    push_pt(&mut pts, stud_len, r_end);
    push_pt(&mut pts, stud_len, 0.0);
    pts
}

/// 生成 GB/T 6170 / NB/T 47027 六角螺母双端 30° 倒角回转包络轮廓（`XY` 平面，绕世界 `X` 轴回转 360° 后与六角棱柱求交）。
pub(crate) fn nut_chamfer_envelope_xy(x0: f64, across_flats_s: f64, nut_h: f64) -> Vec<[f64; 2]> {
    let r_circ = across_flats_s / 3.0_f64.sqrt();
    // 支承圆半径 r_w = 0.49·s（略小于内切圆 0.50·s），30° 倒角与六角各棱面自然相交形成标准双曲面倒角冠
    let r_w = (0.49 * across_flats_s).max(1.0);
    let r_out = r_circ + 1.0;
    let tan30 = 1.0 / 3.0_f64.sqrt();
    let h_out = ((r_out - r_w) * tan30).min(nut_h * 0.42).max(0.2);
    vec![
        [x0, 0.0],
        [x0, r_w],
        [x0 + h_out, r_out],
        [x0 + nut_h - h_out, r_out],
        [x0 + nut_h, r_w],
        [x0 + nut_h, 0.0],
    ]
}

/// 在本地 `+X` 轴 `[x0, x0 + nut_h]` 处创建一颗带双端 30° 倒角的标准 GB/T 6170 正六角螺母实体 `body_name`。
fn build_chamfered_hex_nut_along_x(
    body_name: &str,
    sk_prefix: &str,
    x0: f64,
    across_flats_s: f64,
    nut_h: f64,
) -> Result<(), PluginError> {
    let r_circ = across_flats_s / 3.0_f64.sqrt();
    let mut hex_pts = Vec::with_capacity(6);
    for i in 0..6 {
        let th = (i as f64) * std::f64::consts::FRAC_PI_3;
        hex_pts.push([r_circ * th.cos(), r_circ * th.sin()]);
    }
    let sk_hex = format!("{sk_prefix}_六角");
    cmd("sketch.create", json!({ "plane": "YZ", "name": sk_hex }))?;
    cmd("sketch.line", json!({ "points": hex_pts, "closed": true }))?;
    let mut ex = json!({
        "sketch": sk_hex,
        "distance": nut_h,
        "direction": "positive",
        "operation": "new",
        "body_name": body_name,
    });
    if x0.abs() > 1e-9 {
        ex["start_offset"] = json!(x0);
    }
    cmd("solid.extrude", ex)?;

    let sk_env = format!("{sk_prefix}_倒角包络");
    let env_body = format!("{body_name}_倒角包络");
    let env_pts = nut_chamfer_envelope_xy(x0, across_flats_s, nut_h);
    cmd("sketch.create", json!({ "plane": "XY", "name": sk_env }))?;
    cmd("sketch.line", json!({ "points": env_pts, "closed": true }))?;
    cmd(
        "solid.revolve",
        json!({
            "sketch": sk_env,
            "axis": { "type": "world", "axis": "X" },
            "angle": 360.0,
            "profiles": "all",
            "operation": "new",
            "body_name": env_body,
        }),
    )?;
    cmd(
        "solid.combine",
        json!({
            "target": body_name,
            "tools": [env_body],
            "operation": "intersect",
            "keep_tools": false,
        }),
    )?;
    Ok(())
}

/// 将在本地原点沿 `+X` 轴建好的实体旋转并平移至目标 `(origin, axis)`。
pub(crate) fn orient_body_from_x(
    body_name: &str,
    origin: [f64; 3],
    axis: [f64; 3],
) -> Result<(), PluginError> {
    if let Some((rot_axis, angle_deg)) = align_x_rotation(axis) {
        cmd(
            "solid.move",
            json!({
                "bodies": [body_name],
                "origin": [0.0, 0.0, 0.0],
                "axis": rot_axis,
                "angle": angle_deg,
            }),
        )?;
    }
    if origin[0].abs() > 1e-9 || origin[1].abs() > 1e-9 || origin[2].abs() > 1e-9 {
        cmd(
            "solid.move",
            json!({
                "bodies": [body_name],
                "translate": origin,
            }),
        )?;
    }
    Ok(())
}

/// 沿着指定端面法线 `axis` 创建一颗带双端 30° 倒角的标准 GB/T 6170 正六角螺母并合并到目标实体 `target_body`。
/// `origin` 为螺母贴合平面中心点，`nut_h` 为沿 `axis` 正向的螺母厚度。
#[allow(clippy::too_many_arguments)]
pub(crate) fn join_hex_nut(
    sk_name: &str,
    origin: [f64; 3],
    axis: [f64; 3],
    _u_vec: [f64; 3],
    _v_vec: [f64; 3],
    across_flats_s: f64,
    nut_h: f64,
    target_body: &str,
) -> Result<(), PluginError> {
    let nut_body = format!("{target_body}_{sk_name}_螺母");
    build_chamfered_hex_nut_along_x(&nut_body, sk_name, 0.0, across_flats_s, nut_h)?;
    orient_body_from_x(&nut_body, origin, axis)?;
    cmd(
        "solid.combine",
        json!({
            "target": target_body,
            "tools": [nut_body],
            "operation": "join",
            "keep_tools": false,
        }),
    )?;
    Ok(())
}

/// 将子实体名称去重追加到 `params["sub_bodies"]`，保证质心/重量自检与材质分配完整覆盖。
pub(crate) fn append_sub_bodies(
    params: &mut serde_json::Map<String, Value>,
    bodies: impl IntoIterator<Item = String>,
) {
    let mut list: Vec<String> = params
        .get("sub_bodies")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    for b in bodies {
        if !b.is_empty() && !list.contains(&b) {
            list.push(b);
        }
    }
    if !list.is_empty() {
        params.insert("sub_bodies".into(), json!(list));
    }
}

/// 在法兰螺栓孔中心圆上生成非简化标准“60°外螺纹等长螺柱 + 倒角平垫圈 + 30°双倒角正六角双螺母”环形阵列
/// （以 1 套完整标准紧固件种子 + `solid.pattern.circular` 一次阵列完成，全过程约 15 次宿主调用）。
/// 为避免大量紧固件与主体法兰强行布尔合并导致 B-Rep 耗时爆炸，阵列后的每套紧固件保留为当前组件内独立实体并返回其名称列表。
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
) -> Result<Vec<String>, PluginError> {
    if count == 0 {
        return Ok(Vec::new());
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
    let stud_base = [
        axis_origin[0] + axis[0] * stud_start_off + bolt_circle_r * radial[0],
        axis_origin[1] + axis[1] * stud_start_off + bolt_circle_r * radial[1],
        axis_origin[2] + axis[2] * stud_start_off + bolt_circle_r * radial[2],
    ];
    let (nut_s, nut_h) = hex_nut_dims_mm(bolt_dia_mm);
    let (washer_od, washer_t) = washer_dims_mm(bolt_dia_mm);
    let nut_rel: Vec<f64> = nut_offsets.iter().map(|&n| n - stud_start_off).collect();
    let tag_cn = cn_feature_prefix(tag_prefix);
    let seed = format!("{target_body}_{tag_cn}_紧固件0");
    let max_teeth = if count >= 24 {
        4
    } else if count >= 12 {
        6
    } else {
        10
    };

    // 1. 本地 +X 轴回转生成带 45° 端倒角与 ISO 60° 外螺纹的真实螺柱种子（3 次调用）
    let sk_stud = format!("草图_螺柱_{target_body}_{tag_cn}");
    let stud_pts =
        stud_meridian_profile_xy_with_limit(bolt_dia_mm, stud_len, &nut_rel, nut_h, max_teeth);
    cmd("sketch.create", json!({ "plane": "XY", "name": sk_stud }))?;
    cmd("sketch.line", json!({ "points": stud_pts, "closed": true }))?;
    cmd(
        "solid.revolve",
        json!({
            "sketch": sk_stud,
            "axis": { "type": "world", "axis": "X" },
            "angle": 360.0,
            "profiles": "all",
            "operation": "new",
            "body_name": seed,
        }),
    )?;

    let mut seed_tools: Vec<String> = Vec::new();

    // 2. 带外缘 45° 倒角的 GB/T 97.1 平垫圈（单张 XY 草图一次回转全部垫圈）
    if !washer_offsets.is_empty() {
        let sk_w = format!("草图_垫圈_{target_body}_{tag_cn}");
        let w_body = format!("{seed}_垫圈");
        let r_in = ((bolt_dia_mm * 0.5) - 1.5).max(1.0);
        let r_out = washer_od * 0.5;
        let wc = (washer_t * 0.22).clamp(0.3, 1.0);
        cmd("sketch.create", json!({ "plane": "XY", "name": sk_w }))?;
        for &w_off in washer_offsets {
            let wx = w_off - stud_start_off;
            let w_pts = vec![
                [wx, r_in],
                [wx, (r_out - wc).max(r_in + 0.5)],
                [wx + wc, r_out],
                [wx + washer_t - wc, r_out],
                [wx + washer_t, (r_out - wc).max(r_in + 0.5)],
                [wx + washer_t, r_in],
            ];
            cmd("sketch.line", json!({ "points": w_pts, "closed": true }))?;
        }
        let rep_w = cmd(
            "solid.revolve",
            json!({
                "sketch": sk_w,
                "axis": { "type": "world", "axis": "X" },
                "angle": 360.0,
                "profiles": "all",
                "operation": "new",
                "body_name": w_body,
            }),
        )?;
        let mut pushed_w = false;
        if let Some(arr) = rep_w.get("created_bodies").and_then(|v| v.as_array()) {
            for v in arr {
                if let Some(s) = v.as_str() {
                    seed_tools.push(s.to_string());
                    pushed_w = true;
                }
            }
        }
        if !pushed_w {
            seed_tools.push(w_body);
        }
    }

    // 3. 标准 GB/T 6170 双端 30° 倒角六角螺母：首颗精确建模（7 次调用），其余沿 X 平移复制（每颗仅 1 次调用）
    if let Some(&n0_rel) = nut_rel.first() {
        let nut0 = format!("{seed}_螺母0");
        build_chamfered_hex_nut_along_x(
            &nut0,
            &format!("草图_螺母_{target_body}_{tag_cn}"),
            n0_rel,
            nut_s,
            nut_h,
        )?;
        seed_tools.push(nut0.clone());
        for (idx, &ni_rel) in nut_rel.iter().enumerate().skip(1) {
            let nut_i = format!("{seed}_螺母{idx}");
            cmd(
                "solid.move",
                json!({
                    "bodies": [nut0],
                    "copy": true,
                    "translate": [ni_rel - n0_rel, 0.0, 0.0],
                    "body_name": nut_i,
                }),
            )?;
            seed_tools.push(nut_i);
        }
    }

    // 4. 合并螺柱 + 倒角垫圈 + 30°倒角双螺母为 1 套完整标准紧固件种子，再刚体就位
    if !seed_tools.is_empty() {
        cmd(
            "solid.combine",
            json!({
                "target": seed,
                "tools": seed_tools,
                "operation": "join",
                "keep_tools": false,
            }),
        )?;
    }
    orient_body_from_x(&seed, stud_base, axis)?;

    // 5. 环形阵列全部螺栓副；保留为同组件独立实体（避免几十颗细螺纹强行布尔合入大法兰导致 80s+ 卡顿）
    let mut tools = vec![seed.clone()];
    if count > 1 {
        let pat = cmd(
            "solid.pattern.circular",
            json!({
                "bodies": [seed],
                "axis": { "origin": axis_origin, "dir": axis },
                "count": count,
                "angle": "360 deg",
                "body_name_template": format!("{target_body}_{tag_cn}_紧固件{{i}}"),
                "body_name_start": 1,
            }),
        )?;
        if let Some(arr) = pat.get("created_bodies").and_then(|v| v.as_array()) {
            for v in arr {
                if let Some(s) = v.as_str() {
                    tools.push(s.to_string());
                }
            }
        }
    }
    Ok(tools)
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

#[cfg(test)]
mod fastener_tests {
    use super::{
        align_x_rotation, chinese_component_tag, collect_created_bodies, extract_feature_ref,
        hex_nut_dims_mm, metric_thread_pitch_mm, nut_chamfer_envelope_xy,
        stud_meridian_profile_xy, washer_dims_mm,
    };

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
            assert!((2.0..=10.0).contains(&w_t));
            assert!(s > prev_s && w_od > prev_w);
            prev_s = s;
            prev_w = w_od;
        }
        assert_eq!(hex_nut_dims_mm(16.0), (24.0, 14.8));
        assert_eq!(hex_nut_dims_mm(24.0), (36.0, 21.5));
        assert_eq!(washer_dims_mm(24.0), (44.0, 4.0));
        assert_eq!(washer_dims_mm(42.0), (78.0, 8.0));
        assert_eq!(washer_dims_mm(45.0), (85.0, 8.0));
    }

    #[test]
    fn metric_pitch_and_stud_meridian_match_gb192_gb196() {
        assert_eq!(metric_thread_pitch_mm(16.0), 2.0);
        assert_eq!(metric_thread_pitch_mm(20.0), 2.5);
        assert_eq!(metric_thread_pitch_mm(24.0), 3.0);
        assert_eq!(metric_thread_pitch_mm(36.0), 4.0);
        assert_eq!(metric_thread_pitch_mm(48.0), 5.0);

        // M24 双螺母长 130 mm 等长螺柱：两端均应出现 60° 外螺纹牙型与 45° 端倒角，且母线 x 单调非减、无零径内点
        let (_, m24_h) = hex_nut_dims_mm(24.0);
        let pts = stud_meridian_profile_xy(24.0, 130.0, &[12.0, 96.0], m24_h);
        assert!(pts.len() >= 30, "应包含真实螺纹牙型顶点，当前仅 {} 点", pts.len());
        assert_eq!(pts.first().copied(), Some([0.0, 0.0]));
        assert_eq!(pts.last().copied(), Some([130.0, 0.0]));
        for w in pts.windows(2) {
            assert!(w[1][0] >= w[0][0] - 1e-9, "母线 x 必须单调非减: {:?} -> {:?}", w[0], w[1]);
        }
        let max_r = pts.iter().map(|p| p[1]).fold(0.0_f64, f64::max);
        let min_inner_r = pts[1..pts.len() - 1]
            .iter()
            .map(|p| p[1])
            .fold(f64::INFINITY, f64::min);
        assert!((max_r - 12.0).abs() < 1e-6);
        assert!(min_inner_r > 9.0 && min_inner_r < 10.6, "M24 小径半径异常: {min_inner_r}");
    }

    #[test]
    fn nut_30deg_chamfer_envelope_and_axis_alignment_are_valid() {
        let (s, m) = hex_nut_dims_mm(24.0);
        let env = nut_chamfer_envelope_xy(10.0, s, m);
        assert_eq!(env.len(), 6);
        assert!((env[0][0] - 10.0).abs() < 1e-9 && env[0][1] == 0.0);
        assert!((env[5][0] - (10.0 + m)).abs() < 1e-9 && env[5][1] == 0.0);
        // 30° 倒角高应严格小于螺母半高
        assert!(env[2][0] < env[3][0]);

        // +X 无需旋转，-X 转 180°，+Y 绕 +Z 转 +90°，+Z 绕 -Y 转 +90°
        assert!(align_x_rotation([1.0, 0.0, 0.0]).is_none());
        let (ax_neg, ang_neg) = align_x_rotation([-1.0, 0.0, 0.0]).unwrap();
        assert!((ang_neg - 180.0).abs() < 1e-6 && ax_neg[2].abs() > 0.99);
        let (ax_y, ang_y) = align_x_rotation([0.0, 1.0, 0.0]).unwrap();
        assert!((ang_y - 90.0).abs() < 1e-6 && (ax_y[2] - 1.0).abs() < 1e-6);
        let (ax_z, ang_z) = align_x_rotation([0.0, 0.0, 1.0]).unwrap();
        assert!((ang_z - 90.0).abs() < 1e-6 && (ax_z[1] + 1.0).abs() < 1e-6);
    }

    #[test]
    fn collect_created_bodies_deduplicates_and_falls_back() {
        use serde_json::json;
        assert_eq!(
            collect_created_bodies(&json!({ "body": "主实体" }), "fallback"),
            vec!["主实体"]
        );
        assert_eq!(
            collect_created_bodies(
                &json!({
                    "body": "环0",
                    "created_bodies": ["环0", "环1", "环2", "  ", "环1"]
                }),
                "fallback"
            ),
            vec!["环0", "环1", "环2"]
        );
        assert_eq!(
            collect_created_bodies(&json!({ "created_bodies": ["格栅A", "格栅B"] }), "fallback"),
            vec!["格栅A", "格栅B"]
        );
        assert_eq!(collect_created_bodies(&json!({}), "fallback"), vec!["fallback"]);
        assert!(collect_created_bodies(&json!({}), "").is_empty());
    }

    #[test]
    fn extract_feature_ref_prefers_numeric_or_string_feature_id() {
        use serde_json::json;
        assert_eq!(extract_feature_ref(&json!({ "feature": 42, "name": "Hole1" }), "fb"), "42");
        assert_eq!(extract_feature_ref(&json!({ "feature": 0 }), "fb"), "0");
        assert_eq!(extract_feature_ref(&json!({ "feature": " feat_9 " }), "fb"), "feat_9");
        assert_eq!(extract_feature_ref(&json!({ "feature": "   ", "name": "Extrude7" }), "fb"), "Extrude7");
        assert_eq!(extract_feature_ref(&json!({ "feature": null, "name": "Extrude8" }), "fb"), "Extrude8");
        assert_eq!(extract_feature_ref(&json!({ "name": "" }), "fb"), "fb");
        assert_eq!(extract_feature_ref(&json!({}), "fb"), "fb");
    }

    #[test]
    fn chinese_component_tag_maps_safety_and_preserves_unknown() {
        assert_eq!(chinese_component_tag("ARRESTOR_DN100").as_deref(), Some("阻火器_DN100"));
        assert_eq!(chinese_component_tag("FLAME_ARRESTOR_DN100").as_deref(), Some("阻火器_DN100"));
        assert_eq!(chinese_component_tag("BREATHER_DN150").as_deref(), Some("呼吸阀_DN150"));
        assert_eq!(chinese_component_tag("SHELL_DN1600").as_deref(), Some("筒节_DN1600"));
        assert_eq!(chinese_component_tag("HEAD_FLAT_DN1600").as_deref(), Some("平盖封头_DN1600"));
        assert_eq!(chinese_component_tag("HEAD_THA_DN1600").as_deref(), Some("碟形封头_DN1600"));
        assert_eq!(chinese_component_tag("FIRST"), None);
    }
}
