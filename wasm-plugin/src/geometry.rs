//! 几何构建：骨架阶段只做筒节（`insert-shell`）与串联重排（`pv-sync`）。
//!
//! 关键取舍：
//! - 主轴统一为世界 +X（卧式），与 `angle_convention.horizontal.view_along_axis` 一致；
//!   旧版筒节沿 Z、管口沿 X 的轴向断层在这里一次性消除。
//! - 半径/长度用参数表达式绑定，改参可重建；开孔等布尔运算留到 v0.9。
//! - 任一步失败都回滚已建组件，不留半成品（见 `with_rollback`）。

use crate::catalog;
use crate::error::{failed, invalid};
use crate::schema::{MainComponent, Weld};
use crate::store::{self, cmd};
use crate::topology;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::cell::RefCell;

thread_local! {
    /// 本次调用已创建、尚未提交的组件；失败时据此回滚。
    static ACTIVE_COMPONENT: RefCell<Option<u64>> = const { RefCell::new(None) };
}

fn set_active(id: u64) {
    ACTIVE_COMPONENT.with(|c| *c.borrow_mut() = Some(id));
}

pub fn with_rollback<T>(f: impl FnOnce() -> Result<T, PluginError>) -> Result<T, PluginError> {
    match f() {
        Ok(v) => {
            ACTIVE_COMPONENT.with(|c| *c.borrow_mut() = None);
            Ok(v)
        }
        Err(e) => {
            let id = ACTIVE_COMPONENT.with(|c| c.borrow_mut().take());
            if let Some(id) = id {
                let _ = cmd("component.delete", json!({ "component": id }));
            }
            Err(e)
        }
    }
}

#[derive(Debug, Deserialize)]
struct ShellInput {
    #[serde(default)]
    diameter_basis: Option<String>,
    diameter_mm: f64,
    nominal_thickness_mm: f64,
    #[serde(default)]
    negative_tolerance_mm: Option<f64>,
    #[serde(default)]
    corrosion_allowance_mm: Option<f64>,
    length_mm: f64,
    #[serde(default)]
    longitudinal_seam_angle_deg: Option<f64>,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    if_revision: Option<u64>,
}

fn create_component(tag: &str) -> Result<(u64, String, String), PluginError> {
    let created = cmd("component.create", json!({ "parent": 0, "activate": true }))?;
    let id = created
        .get("component")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| failed("component.create", "返回值缺少 component ID"))?;
    set_active(id);
    let name = format!("{tag}_c{id}");
    let body = format!("{tag}_Body_{id}");
    cmd(
        "component.rename",
        json!({ "component": id, "name": name }),
    )?;
    Ok((id, name, body))
}

fn add_param(name: &str, value_mm: f64) -> Result<(), PluginError> {
    cmd(
        "parameters.add",
        json!({ "name": name, "expression": format!("{value_mm} mm") }),
    )?;
    Ok(())
}

/// 新增一个筒节，接在现有主构件末尾。
pub fn insert_shell(raw: &Value) -> Result<Value, PluginError> {
    let input: ShellInput = serde_json::from_value(raw.clone())
        .map_err(|e| invalid("input", format!("参数解析失败：{e}")))?;

    let basis = input
        .diameter_basis
        .as_deref()
        .unwrap_or("ID")
        .to_ascii_uppercase();
    if basis != "ID" && basis != "OD" {
        return Err(invalid("diameter_basis", "直径基准只能是 ID 或 OD"));
    }
    let t = input.nominal_thickness_mm;
    let d = input.diameter_mm;
    let di = if basis == "OD" {
        d - 2.0 * t
    } else {
        d
    };
    if !(100.0..=10000.0).contains(&di) {
        return Err(invalid(
            "diameter_mm",
            format!("折算内径 {di:.1} mm 超出 100 ~ 10000 mm"),
        ));
    }
    if !(2.0..=300.0).contains(&t) {
        return Err(invalid("nominal_thickness_mm", "壁厚需在 2 ~ 300 mm 之间"));
    }
    if !(10.0..=50000.0).contains(&input.length_mm) {
        return Err(invalid("length_mm", "筒节长度需在 10 ~ 50000 mm 之间"));
    }
    let seam = input.longitudinal_seam_angle_deg.unwrap_or(0.0);
    if !(0.0..360.0).contains(&seam) {
        return Err(invalid(
            "longitudinal_seam_angle_deg",
            "纵焊缝方位角需在 0° ~ 360° 之间",
        ));
    }
    let grade = input.material.as_deref().unwrap_or("Q345R");
    let host_material = catalog::host_material(grade)?;

    let mut doc = store::open(input.if_revision)?;
    let start_mm = {
        let assembly = doc.assembly().cloned().unwrap_or_default();
        let slots =
            topology::layout(&assembly.main_components).map_err(|e| invalid("assembly", e))?;
        slots.last().map(|s| s.end_mm()).unwrap_or(0.0)
    };

    let id = doc.next_id("shell");
    control::progress(0.15, &format!("创建筒节 {id}：DN{di:.0} × {t:.0} × {}", input.length_mm));

    let (comp_id, comp_name, body) = create_component(&format!("SHELL_DN{di:.0}"))?;
    let p_id = format!("PV_S{comp_id}_ID");
    let p_t = format!("PV_S{comp_id}_T");
    let p_l = format!("PV_S{comp_id}_L");
    add_param(&p_id, di)?;
    add_param(&p_t, t)?;
    add_param(&p_l, input.length_mm)?;

    control::progress(0.55, "外筒生成");
    cmd(
        "solid.cylinder",
        json!({
            "radius": format!("{p_id}/2 + {p_t}"),
            "height": p_l,
            "base": [start_mm, 0.0, 0.0],
            "axis": [1.0, 0.0, 0.0],
            "operation": "new",
            "body_name": body,
        }),
    )?;

    control::progress(0.80, "内腔切除");
    cmd(
        "solid.cylinder",
        json!({
            "radius": format!("{p_id}/2"),
            "height": input.length_mm + 20.0,
            "base": [start_mm - 10.0, 0.0, 0.0],
            "axis": [1.0, 0.0, 0.0],
            "operation": "cut",
            "targets": [body],
        }),
    )?;

    cmd(
        "material.assign",
        json!({ "bodies": [body], "material": host_material }),
    )?;

    let mut params = Map::new();
    params.insert("diameter_basis".into(), json!(basis));
    params.insert("diameter_mm".into(), json!(d));
    params.insert("nominal_thickness_mm".into(), json!(t));
    params.insert("negative_tolerance_mm".into(), json!(input.negative_tolerance_mm.unwrap_or(0.3)));
    params.insert(
        "corrosion_allowance_mm".into(),
        json!(input.corrosion_allowance_mm.unwrap_or(2.0)),
    );
    params.insert("length_mm".into(), json!(input.length_mm));
    params.insert("material".into(), json!(grade));
    params.insert("body".into(), json!(body));
    params.insert("component_name".into(), json!(comp_name));
    params.insert("start_x_mm".into(), json!(start_mm));
    params.insert("param_id".into(), json!(p_id));
    params.insert("param_t".into(), json!(p_t));
    params.insert("param_l".into(), json!(p_l));

    let end_mm = start_mm + input.length_mm;
    {
        let assembly = doc.assembly_mut();
        assembly.main_components.push(MainComponent {
            id: id.clone(),
            kind: "shell".into(),
            component: comp_name.clone(),
            params,
            extra: Map::new(),
        });
        let weld_id = doc.next_id("w_long");
        doc.assembly_mut().welds.push(Weld {
            id: weld_id,
            kind: "longitudinal".into(),
            joint: None,
            component_id: Some(id.clone()),
            attachment_id: None,
            angle_deg: Some(seam),
            detection_ratio_pct: None,
            grade: None,
            extra: Map::new(),
        });
    }

    let revision = store::save(&mut doc)?;
    Ok(json!({
        "ok": true,
        "kind": "shell",
        "id": id,
        "component": comp_name,
        "body": body,
        "start_mm": start_mm,
        "end_mm": end_mm,
        "data_revision": revision,
    }))
}

/// 按串联拓扑重排主构件：只做刚体平移，位移量 = 目标起点 − 已记起点，天然幂等。
pub fn sync_layout() -> Result<Value, PluginError> {
    let mut doc = store::open(None)?;
    let assembly = doc.assembly().cloned().unwrap_or_default();
    let slots = topology::layout(&assembly.main_components).map_err(|e| invalid("assembly", e))?;

    let mut moved: Vec<Value> = Vec::new();
    for (idx, slot) in slots.iter().enumerate() {
        let (body, stored) = {
            let c = &assembly.main_components[idx];
            (
                c.params.get("body").and_then(|v| v.as_str()).map(str::to_string),
                c.params.get("start_x_mm").and_then(|v| v.as_f64()).unwrap_or(slot.start_mm),
            )
        };
        let dx = slot.start_mm - stored;
        if dx.abs() < 1e-6 {
            continue;
        }
        let Some(body) = body else {
            return Err(invalid(
                "assembly",
                format!("主构件 {} 没有记录 body，无法重排（请重新插入）", slot.id),
            ));
        };
        cmd(
            "solid.move",
            json!({ "bodies": [body], "translate": [dx, 0.0, 0.0] }),
        )?;
        doc.assembly_mut().main_components[idx]
            .params
            .insert("start_x_mm".into(), json!(slot.start_mm));
        moved.push(json!({ "id": slot.id, "dx_mm": dx, "x_mm": slot.start_mm }));
    }

    let revision = if moved.is_empty() {
        doc.data_revision
    } else {
        store::save(&mut doc)?
    };
    Ok(json!({
        "ok": true,
        "moved": moved,
        "data_revision": revision,
    }))
}
