//! 组件与特征中文化命名体系及组件创建辅助。

use super::*;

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
pub(super) fn sanitize_display_tag(tag: &str) -> String {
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


pub(super) fn create_component_inner(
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

