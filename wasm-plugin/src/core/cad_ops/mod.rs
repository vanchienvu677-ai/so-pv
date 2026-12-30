//! 宿主 CAD 高层建模原语、子操作回滚与调用预算（SolidCraft 256 host_calls 约束）。

use crate::core::context::{self, RollbackResources};
use crate::craft::plugin::types::PluginError;
use crate::error::{failed, invalid};
use crate::schema::MainComponent;
use crate::store::{self, cmd};
use crate::topology;
use serde_json::{json, Value};


mod fasteners;
mod flange_ops;
mod naming;

pub(crate) use fasteners::*;
pub(crate) use flange_ops::*;
pub(crate) use naming::*;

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
