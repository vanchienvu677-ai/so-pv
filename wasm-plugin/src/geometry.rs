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

#[derive(Debug, Deserialize)]
struct HeadInput {
    #[serde(default)]
    diameter_basis: Option<String>,
    diameter_mm: f64,
    nominal_thickness_mm: f64,
    #[serde(default)]
    min_formed_thickness_mm: Option<f64>,
    #[serde(default)]
    straight_flange_mm: Option<f64>,
    #[serde(default)]
    direction: Option<String>,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    if_revision: Option<u64>,
}

/// 三次贝塞尔逼近四分之一圆的控制系数。
const KAPPA: f64 = 0.552_284_749_830_793_4;

fn sgn(v: f64, sign: f64) -> f64 {
    sign * v
}

/// 新增一个 EHA 2:1 椭圆封头主构件（GB/T 25198）。
///
/// 截面画在 XY 平面：X = 轴向，Y = 半径；绕 X 轴回转 360°。
/// `direction: "-X"` 表示封头朝左（左封头），只能作为第一个主构件插入，
/// 允许其占据负 X（切线与装配点 0 对齐），避免与筒节重叠。
pub fn insert_head(raw: &Value) -> Result<Value, PluginError> {
    let input: HeadInput = serde_json::from_value(raw.clone())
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
    let di = if basis == "OD" {
        input.diameter_mm - 2.0 * t
    } else {
        input.diameter_mm
    };
    if !(300.0..=3000.0).contains(&di) {
        return Err(invalid(
            "diameter_mm",
            format!("折算内径 {di:.1} mm 超出 GB/T 25198 EHA 系列 300 ~ 3000 mm"),
        ));
    }
    if !(2.0..=200.0).contains(&t) {
        return Err(invalid("nominal_thickness_mm", "壁厚需在 2 ~ 200 mm 之间"));
    }
    if let Some(min_t) = input.min_formed_thickness_mm {
        if min_t > t {
            return Err(invalid(
                "min_formed_thickness_mm",
                "最小成形厚度不能大于名义厚度（成形只会减薄）",
            ));
        }
    }
    let h2 = input.straight_flange_mm.unwrap_or(40.0);
    if !(20.0..=100.0).contains(&h2) {
        return Err(invalid("straight_flange_mm", "直边高度 h2 需在 20 ~ 100 mm 之间"));
    }
    let dir = input.direction.as_deref().unwrap_or("+X").to_ascii_uppercase();
    if dir != "+X" && dir != "-X" {
        return Err(invalid("direction", "朝向只能是 +X 或 -X"));
    }
    let sign = if dir == "-X" { -1.0 } else { 1.0 };
    let grade = input.material.as_deref().unwrap_or("Q345R");
    let host_material = catalog::host_material(grade)?;

    let mut doc = store::open(input.if_revision)?;
    let (cursor, prev_id) = {
        let assembly = doc.assembly().cloned().unwrap_or_default();
        let slots =
            topology::layout(&assembly.main_components).map_err(|e| invalid("assembly", e))?;
        (
            slots.last().map(|s| s.end_mm()).unwrap_or(0.0),
            assembly.main_components.last().map(|c| c.id.clone()),
        )
    };
    if dir == "-X" && cursor.abs() > 1e-9 {
        return Err(invalid(
            "direction",
            "朝左(-X)的封头只能作为第一个主构件插入；请在空装配点上先插左封头，再插筒节",
        ));
    }

    // EHA 2:1：椭圆深度 = Di/4，总深度 H = Di/4 + 直边 h2。
    let depth = di / 4.0;
    let h_total = depth + h2;
    let start_mm = if dir == "-X" { cursor - h_total } else { cursor };
    let end_mm = if dir == "-X" { cursor } else { cursor + h_total };
    let tangent_x = if dir == "-X" { end_mm } else { start_mm };

    let id = doc.next_id("head");
    control::progress(0.15, &format!("创建封头 {id}：EHA DN{di:.0} × δ{t:.0}"));

    let (comp_id, comp_name, body) = create_component(&format!("HEAD_EHA_DN{di:.0}"))?;
    let a = di / 2.0;
    let b = depth;
    let ao = a + t;
    let bo = b + t;
    let sk = format!("Sk_Head_{comp_id}");

    cmd("sketch.create", json!({ "plane": "XY", "name": sk }))?;
    // 端面（切线处环形）→ 外壁直边 → 外椭圆 → 顶点 → 内椭圆 → 内壁直边 → 闭合
    let px = |x: f64| sgn(x, sign);
    cmd(
        "sketch.line",
        json!({ "points": [[px(0.0), a], [px(0.0), ao], [px(h2), ao]] }),
    )?;
    cmd(
        "sketch.spline.control_point",
        json!({ "points": [
            [px(h2), ao],
            [px(h2 + KAPPA * bo), ao],
            [px(h2 + bo), KAPPA * ao],
            [px(h2 + bo), 0.0]
        ]}),
    )?;
    cmd(
        "sketch.line",
        json!({ "points": [[px(h2 + bo), 0.0], [px(h2 + b), 0.0]] }),
    )?;
    cmd(
        "sketch.spline.control_point",
        json!({ "points": [
            [px(h2 + b), 0.0],
            [px(h2 + b), KAPPA * a],
            [px(h2 + KAPPA * b), a],
            [px(h2), a]
        ]}),
    )?;
    cmd(
        "sketch.line",
        json!({ "points": [[px(h2), a], [px(0.0), a]] }),
    )?;

    control::progress(0.70, "绕 X 轴回转");
    cmd(
        "solid.revolve",
        json!({ "axis": "X", "angle": "360 deg", "profiles": "all", "body_name": body }),
    )?;
    if tangent_x.abs() > 1e-9 {
        cmd(
            "solid.move",
            json!({ "bodies": [body], "translate": [tangent_x, 0.0, 0.0] }),
        )?;
    }
    cmd(
        "material.assign",
        json!({ "bodies": [body], "material": host_material }),
    )?;

    let mut params = Map::new();
    params.insert("standard".into(), json!("GB/T 25198-2023"));
    params.insert("head_type".into(), json!("EHA"));
    params.insert("diameter_basis".into(), json!(basis));
    params.insert("diameter_mm".into(), json!(input.diameter_mm));
    params.insert("nominal_thickness_mm".into(), json!(t));
    params.insert(
        "min_formed_thickness_mm".into(),
        json!(input.min_formed_thickness_mm.unwrap_or(t)),
    );
    params.insert("straight_flange_mm".into(), json!(h2));
    params.insert("total_depth_mm".into(), json!(h_total));
    params.insert("direction".into(), json!(dir));
    params.insert("material".into(), json!(grade));
    params.insert("body".into(), json!(body));
    params.insert("component_name".into(), json!(comp_name));
    params.insert("start_x_mm".into(), json!(start_mm));

    {
        let assembly = doc.assembly_mut();
        assembly.main_components.push(MainComponent {
            id: id.clone(),
            kind: "elliptical_head".into(),
            component: comp_name.clone(),
            params,
            extra: Map::new(),
        });
        if let Some(prev) = prev_id {
            let weld_id = doc.next_id("w_girth");
            doc.assembly_mut().welds.push(Weld {
                id: weld_id,
                kind: "girth".into(),
                joint: Some(vec![prev, id.clone()]),
                component_id: None,
                attachment_id: None,
                angle_deg: None,
                detection_ratio_pct: None,
                grade: None,
                extra: Map::new(),
            });
        }
    }

    let revision = store::save(&mut doc)?;
    Ok(json!({
        "ok": true,
        "kind": "elliptical_head",
        "id": id,
        "component": comp_name,
        "body": body,
        "start_mm": start_mm,
        "end_mm": end_mm,
        "total_depth_mm": h_total,
        "data_revision": revision,
    }))
}
