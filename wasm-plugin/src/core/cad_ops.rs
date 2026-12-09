//! 宿主 CAD 高层建模原语、子操作回滚与调用预算（SolidCraft 256 host_calls 约束）。

use crate::craft::plugin::types::PluginError;
use crate::error::{failed, invalid};
use crate::schema::MainComponent;
use crate::store::{self, cmd};
use crate::topology;
use serde_json::json;
use std::cell::RefCell;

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

thread_local! {
    // 仅为失败后仍要继续的子操作追踪新资源。整次入口失败交给宿主回滚。
    static ACTIVE_RESOURCES: RefCell<Option<RollbackResources>> = const { RefCell::new(None) };
}

#[derive(Default)]
struct RollbackResources {
    components: Vec<u64>,
    parameters: Vec<String>,
}

/// 内层 Err 是已清理的子操作失败，外层 Err 必须结束整次入口，由宿主撤销。
pub(crate) fn try_with_rollback<T>(
    f: impl FnOnce() -> Result<T, PluginError>,
) -> Result<Result<T, PluginError>, PluginError> {
    let before = store::raw_document()?;
    ACTIVE_RESOURCES.with(|resources| *resources.borrow_mut() = Some(RollbackResources::default()));
    let result = f();
    let resources = ACTIVE_RESOURCES.with(|resources| resources.borrow_mut().take().unwrap());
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
    ACTIVE_RESOURCES.with(|resources| {
        if let Some(resources) = resources.borrow_mut().as_mut() {
            resources.components.push(id);
        }
    });
    let name = format!("{tag}_c{id}");
    let body = format!("{tag}_Body_{id}");
    cmd("component.rename", json!({ "component": id, "name": name }))?;
    Ok((id, name, body))
}

pub(crate) fn rotate_vertical_body(body: &str) -> Result<(), PluginError> {
    cmd(
        "solid.move",
        json!({
            "bodies": [body],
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
    ACTIVE_RESOURCES.with(|resources| {
        if let Some(resources) = resources.borrow_mut().as_mut() {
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
