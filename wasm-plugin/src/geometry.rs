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

pub(crate) fn create_component(tag: &str) -> Result<(u64, String, String), PluginError> {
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

pub(crate) fn add_param(name: &str, value_mm: f64) -> Result<(), PluginError> {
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

    // 附属件跟随父件：目标位置由拓扑重新推导，位移 = 目标 − 已记（幂等）。
    for idx in 0..assembly.attachments.len() {
        let att = &assembly.attachments[idx];
        let Some(target) = topology::attachment_x(att, &slots) else {
            continue;
        };
        let (body, stored) = (
            att.params.get("body").and_then(|v| v.as_str()).map(str::to_string),
            att.params.get("abs_x_mm").and_then(|v| v.as_f64()),
        );
        let (Some(body), Some(stored)) = (body, stored) else {
            continue;
        };
        let dx = target - stored;
        if dx.abs() < 1e-6 {
            continue;
        }
        cmd(
            "solid.move",
            json!({ "bodies": [body], "translate": [dx, 0.0, 0.0] }),
        )?;
        doc.assembly_mut().attachments[idx]
            .params
            .insert("abs_x_mm".into(), json!(target));
        moved.push(json!({ "id": att.id, "dx_mm": dx, "x_mm": target }));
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

#[derive(Debug, Deserialize)]
struct NozzleInput {
    parent_id: String,
    dn: f64,
    #[serde(default)]
    tag: Option<String>,
    #[serde(default)]
    angle_deg: f64,
    axial_pos_mm: f64,
    #[serde(default)]
    axial_ref: Option<String>,
    #[serde(default)]
    pipe_series: Option<String>,
    #[serde(default)]
    pipe_od_mm: Option<f64>,
    #[serde(default)]
    pipe_thickness_mm: Option<f64>,
    #[serde(default)]
    projection_from: Option<String>,
    #[serde(default)]
    projection_mm: Option<f64>,
    #[serde(default)]
    inner_protrusion_mm: Option<f64>,
    #[serde(default)]
    flange_standard: Option<String>,
    #[serde(default)]
    pressure_rating: Option<String>,
    #[serde(default)]
    flange_type: Option<String>,
    #[serde(default)]
    facing: Option<String>,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    if_revision: Option<u64>,
}

/// 方位角 → 径向单位向量。卧式：沿 +X 看，0° 为 +Y，顺时针。
/// 该约定与 Schema `angle_convention.horizontal` 一致，PoC 目视确认后冻结。
pub fn radial_dir(angle_deg: f64) -> [f64; 3] {
    let a = angle_deg.to_radians();
    [0.0, a.cos(), -a.sin()]
}

/// 管口贴合标记的几何位置：父件外表面点、接管起点、总长。
/// 返回 (surface, start, length)；`start` 已含内伸段，`length` = 外伸 + 内伸。
pub fn nozzle_geometry(
    x_abs: f64,
    di: f64,
    t: f64,
    angle_deg: f64,
    inner: f64,
    projection: f64,
) -> ([f64; 3], [f64; 3], f64) {
    let r_out = di / 2.0 + t;
    let d = radial_dir(angle_deg);
    let surface = [x_abs, d[1] * r_out, d[2] * r_out];
    let start = [
        surface[0] - d[0] * inner,
        surface[1] - d[1] * inner,
        surface[2] - d[2] * inner,
    ];
    (surface, start, projection + inner)
}

/// 接管外径：GB/T 17395 / HG/T 20592 的 A（英制）与 B（公制）系列常用档。
fn pipe_od(dn: f64, series: &str) -> Option<f64> {
    const A: &[(f64, f64)] = &[
        (15.0, 21.3), (20.0, 26.9), (25.0, 33.7), (32.0, 42.4), (40.0, 48.3),
        (50.0, 60.3), (65.0, 76.1), (80.0, 88.9), (100.0, 114.3), (125.0, 139.7),
        (150.0, 168.3), (200.0, 219.1), (250.0, 273.0), (300.0, 323.9),
    ];
    const B: &[(f64, f64)] = &[
        (15.0, 18.0), (20.0, 25.0), (25.0, 32.0), (32.0, 38.0), (40.0, 45.0),
        (50.0, 57.0), (65.0, 76.0), (80.0, 89.0), (100.0, 108.0), (125.0, 133.0),
        (150.0, 159.0), (200.0, 219.0), (250.0, 273.0), (300.0, 325.0),
    ];
    let table = if series.eq_ignore_ascii_case("B") { B } else { A };
    table.iter().find(|(d, _)| (*d - dn).abs() < 1e-9).map(|(_, od)| *od)
}

/// 新增一个管口（骨架期：接管颈贴合标记，**不切除筒体材料**）。
pub fn insert_nozzle(raw: &Value) -> Result<Value, PluginError> {
    let input: NozzleInput = serde_json::from_value(raw.clone())
        .map_err(|e| invalid("input", format!("参数解析失败：{e}")))?;

    if !(15.0..=300.0).contains(&input.dn) {
        return Err(invalid("dn", "骨架期管口 DN 支持 15 ~ 300"));
    }
    if !(0.0..360.0).contains(&input.angle_deg) {
        return Err(invalid("angle_deg", "方位角需在 0° ~ 360° 之间"));
    }
    let series = input.pipe_series.as_deref().unwrap_or("A").to_ascii_uppercase();
    if series != "A" && series != "B" {
        return Err(invalid("pipe_series", "接管系列只能是 A（英制）或 B（公制）"));
    }
    let od = match input.pipe_od_mm {
        Some(v) => v,
        None => pipe_od(input.dn, &series).ok_or_else(|| {
            invalid(
                "pipe_od_mm",
                format!("DN{} 不在骨架期的 {series} 系列表中，请显式填写接管外径", input.dn),
            )
        })?,
    };
    let wall = input.pipe_thickness_mm.unwrap_or(6.0);
    if !(1.0..od / 2.0).contains(&wall) {
        return Err(invalid("pipe_thickness_mm", "接管壁厚需大于 1 mm 且小于外半径"));
    }
    let projection = input.projection_mm.unwrap_or(200.0);
    if !(50.0..=2000.0).contains(&projection) {
        return Err(invalid("projection_mm", "外伸长度需在 50 ~ 2000 mm 之间"));
    }
    let inner = input.inner_protrusion_mm.unwrap_or(0.0);
    if !(0.0..=500.0).contains(&inner) {
        return Err(invalid("inner_protrusion_mm", "内伸长度需在 0 ~ 500 mm 之间"));
    }
    let projection_from = input
        .projection_from
        .as_deref()
        .unwrap_or("shell_od")
        .to_ascii_lowercase();
    if projection_from != "shell_od" && projection_from != "flange_face" {
        return Err(invalid("projection_from", "外伸基准只能是 shell_od 或 flange_face"));
    }
    let grade = input.material.as_deref().unwrap_or("S30408");
    let host_material = catalog::host_material(grade)?;

    let mut doc = store::open(input.if_revision)?;
    let (slot, di, t) = {
        let assembly = doc.assembly().cloned().unwrap_or_default();
        let slots =
            topology::layout(&assembly.main_components).map_err(|e| invalid("assembly", e))?;
        let comp = assembly
            .main_components
            .iter()
            .find(|c| c.id == input.parent_id)
            .ok_or_else(|| invalid("parent_id", format!("找不到父主构件 {}", input.parent_id)))?;
        if comp.kind != "shell" {
            return Err(invalid(
                "parent_id",
                "骨架期管口只支持挂在筒节上；封头接管随后续增量交付",
            ));
        }
        let slot = slots
            .iter()
            .find(|s| s.id == comp.id)
            .cloned()
            .ok_or_else(|| invalid("parent_id", "父件缺少串联槽位"))?;
        let di = comp
            .params
            .get("diameter_mm")
            .and_then(|v| v.as_f64())
            .ok_or_else(|| invalid("parent_id", "父件缺少直径参数"))?;
        let t = comp
            .params
            .get("nominal_thickness_mm")
            .and_then(|v| v.as_f64())
            .ok_or_else(|| invalid("parent_id", "父件缺少壁厚参数"))?;
        (slot, di, t)
    };

    let axial_ref = input.axial_ref.as_deref().unwrap_or("left_tl").to_string();
    if axial_ref != "left_tl" && axial_ref != "right_tl" {
        return Err(invalid("axial_ref", "轴向基准只能是 left_tl 或 right_tl"));
    }
    if input.axial_pos_mm < 0.0 || input.axial_pos_mm > slot.length_mm {
        return Err(invalid(
            "axial_pos_mm",
            format!(
                "轴向位置需在父筒节 0 ~ {:.1} mm 范围内",
                slot.length_mm
            ),
        ));
    }
    let x_abs = if axial_ref == "right_tl" {
        slot.end_mm() - input.axial_pos_mm
    } else {
        slot.start_mm + input.axial_pos_mm
    };

    // 贴合标记：从父筒体外表面起，沿径向伸出；内伸段向里，但不切材料。
    let (surface, start, length) =
        nozzle_geometry(x_abs, di, t, input.angle_deg, inner, projection);
    let d = radial_dir(input.angle_deg);
    let _ = surface;

    let id = doc.next_id("nozzle");
    let tag = input
        .tag
        .clone()
        .unwrap_or_else(|| format!("N{}", doc.assembly().map(|a| a.attachments.len() + 1).unwrap_or(1)));
    control::progress(0.2, &format!("创建管口 {tag}：DN{} ∠{:.0}°", input.dn, input.angle_deg));

    let (comp_id, comp_name, body) = create_component(&format!("NOZZLE_{tag}_DN{:.0}", input.dn))?;
    cmd(
        "solid.cylinder",
        json!({
            "radius": od / 2.0,
            "height": length,
            "base": start,
            "axis": d,
            "operation": "new",
            "body_name": body,
        }),
    )?;
    cmd(
        "solid.cylinder",
        json!({
            "radius": od / 2.0 - wall,
            "height": length + 20.0,
            "base": [start[0] - d[0] * 10.0, start[1] - d[1] * 10.0, start[2] - d[2] * 10.0],
            "axis": d,
            "operation": "cut",
            "targets": [body],
        }),
    )?;
    cmd(
        "material.assign",
        json!({ "bodies": [body], "material": host_material }),
    )?;

    let mut params = Map::new();
    params.insert("tag".into(), json!(tag));
    params.insert("dn".into(), json!(input.dn));
    params.insert("pipe_series".into(), json!(series));
    params.insert("pipe_od_mm".into(), json!(od));
    params.insert("pipe_thickness_mm".into(), json!(wall));
    params.insert("flange_standard".into(), json!(input.flange_standard.unwrap_or_else(|| "HG/T 20592-2009".into())));
    params.insert("pressure_rating".into(), json!(input.pressure_rating.unwrap_or_else(|| "PN16".into())));
    params.insert("flange_type".into(), json!(input.flange_type.unwrap_or_else(|| "WN".into())));
    params.insert("facing".into(), json!(input.facing.unwrap_or_else(|| "RF".into())));
    params.insert("axial_ref".into(), json!(axial_ref));
    params.insert("axial_pos_mm".into(), json!(input.axial_pos_mm));
    params.insert("angle_deg".into(), json!(input.angle_deg));
    params.insert("projection_from".into(), json!(projection_from));
    params.insert("projection_mm".into(), json!(projection));
    params.insert("inner_protrusion_mm".into(), json!(inner));
    params.insert("material".into(), json!(grade));
    params.insert("body".into(), json!(body));
    params.insert("component_name".into(), json!(comp_name));
    params.insert("abs_x_mm".into(), json!(x_abs));
    // 骨架期硬标注：贴合标记，筒体未开孔。
    params.insert("opening".into(), json!("not_cut"));

    {
        let assembly = doc.assembly_mut();
        assembly.attachments.push(crate::schema::Attachment {
            id: id.clone(),
            kind: "nozzle_manhole".into(),
            parent_id: Some(input.parent_id.clone()),
            component: Some(comp_name.clone()),
            params,
            extra: Map::new(),
        });
        let weld_id = doc.next_id("w_nozzle");
        doc.assembly_mut().welds.push(Weld {
            id: weld_id,
            kind: "nozzle".into(),
            joint: None,
            component_id: None,
            attachment_id: Some(id.clone()),
            angle_deg: None,
            detection_ratio_pct: None,
            grade: None,
            extra: Map::new(),
        });
    }

    let revision = store::save(&mut doc)?;
    Ok(json!({
        "ok": true,
        "kind": "nozzle",
        "id": id,
        "tag": tag,
        "parent_id": input.parent_id,
        "component": comp_name,
        "body": body,
        "angle_deg": input.angle_deg,
        "x_mm": x_abs,
        "opening": "not_cut",
        "note": "骨架期管口为贴合标记，未切除筒体材料",
        "data_revision": revision,
    }))
}

#[cfg(test)]
mod nozzle_tests {
    use super::{nozzle_geometry, radial_dir};

    #[test]
    fn top_nozzle_starts_at_shell_od() {
        let (surface, start, len) = nozzle_geometry(1200.0, 2400.0, 14.0, 0.0, 0.0, 200.0);
        assert_eq!(surface, [1200.0, 1214.0, 0.0]);
        assert_eq!(start, surface);
        assert_eq!(len, 200.0);
    }

    #[test]
    fn ninety_degree_nozzle_sits_on_minus_z() {
        let (surface, _, _) = nozzle_geometry(1200.0, 2400.0, 14.0, 90.0, 0.0, 200.0);
        assert!((surface[1]).abs() < 1e-9);
        assert!((surface[2] + 1214.0).abs() < 1e-9);
    }

    #[test]
    fn inner_protrusion_moves_start_inward() {
        let (surface, start, len) = nozzle_geometry(0.0, 2400.0, 14.0, 0.0, 50.0, 200.0);
        assert_eq!(start[1], surface[1] - 50.0);
        assert_eq!(len, 250.0);
    }

    #[test]
    fn zero_degrees_points_up() {
        assert_eq!(radial_dir(0.0), [0.0, 1.0, 0.0]);
    }

    #[test]
    fn ninety_degrees_points_to_minus_z() {
        let d = radial_dir(90.0);
        assert!((d[1]).abs() < 1e-12);
        assert!((d[2] + 1.0).abs() < 1e-12);
    }

    #[test]
    fn one_eighty_points_down() {
        let d = radial_dir(180.0);
        assert!((d[1] + 1.0).abs() < 1e-12);
    }
}
