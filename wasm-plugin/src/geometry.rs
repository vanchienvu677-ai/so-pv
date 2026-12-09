//! 几何构建：骨架阶段只做筒节（`insert-shell`）与串联重排（`pv-sync`）。
//!
//! 关键取舍：
//! - 主轴统一为世界 +X（卧式），与 `angle_convention.horizontal.view_along_axis` 一致；
//!   旧版筒节沿 Z、管口沿 X 的轴向断层在这里一次性消除。
//! - 半径/长度用参数表达式绑定，改参可重建；开孔等布尔运算留到 v0.9。
//! - 整体失败由宿主回滚；需要继续执行的子操作单独清理。

use crate::catalog;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::{failed, invalid};
use crate::parent_resolve::{head_outer_surface_x, resolve_axial_x, resolve_parent};
use crate::schema::{MainComponent, Weld};
use crate::store::{self, cmd};
use crate::topology;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::cell::RefCell;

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
    let di = if basis == "OD" { d - 2.0 * t } else { d };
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
    let (start_mm, previous) = main_insertion_point(&doc)?;
    let prev_id = previous.map(|component| component.id.clone());

    let id = doc.next_id("shell");
    control::progress(
        0.15,
        &format!("创建筒节 {id}：DN{di:.0} × {t:.0} × {}", input.length_mm),
    );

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
            "height": format!("{p_l} + 20 mm"),
            "base": [start_mm - 10.0, 0.0, 0.0],
            "axis": [1.0, 0.0, 0.0],
            "operation": "cut",
            "targets": [body],
        }),
    )?;

    let preview = store::is_preview();
    if !preview {
        cmd(
            "material.assign",
            json!({ "bodies": [body], "material": host_material }),
        )?;
    }

    let mut params = Map::new();
    params.insert("standard".into(), json!("GB/T 150.3-2024"));
    params.insert("diameter_basis".into(), json!(basis));
    params.insert("diameter_mm".into(), json!(d));
    params.insert("nominal_thickness_mm".into(), json!(t));
    params.insert(
        "negative_tolerance_mm".into(),
        json!(input.negative_tolerance_mm.unwrap_or(0.3)),
    );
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
        if let Some(prev) = prev_id {
            let girth_id = doc.next_id("w_girth");
            doc.assembly_mut().welds.push(Weld {
                id: girth_id,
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

    let (revision, _) = store::commit_or_preview(&mut doc)?;
    Ok(json!({
        "ok": true,
        "preview": preview,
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
#[derive(Deserialize, Default)]
struct RevisionInput {
    #[serde(default)]
    if_revision: Option<u64>,
}

pub fn sync_layout(raw: &Value) -> Result<Value, PluginError> {
    let input: RevisionInput = if raw.is_null() {
        RevisionInput::default()
    } else {
        serde_json::from_value(raw.clone())
            .map_err(|e| invalid("if_revision", format!("数据修订号格式错误：{e}")))?
    };
    let mut doc = store::open(input.if_revision)?;
    let assembly = doc.assembly().cloned().unwrap_or_default();
    let vertical = assembly.orientation.eq_ignore_ascii_case("vertical");
    let slots = topology::layout(&assembly.main_components).map_err(|e| invalid("assembly", e))?;
    let origin = assembly.origin_mm;

    // 位移轴向：卧式 X，立式 Z。
    let mut moved: Vec<Value> = Vec::new();
    let move_by =
        |component: &str, body: &str, delta: f64, axis: usize| -> Result<(), PluginError> {
            // 位移特征归目标组件，之后编辑其他构件时不能连带删掉这次位移。
            cmd("component.activate", json!({ "component": component }))?;
            let mut translate = [0.0_f64; 3];
            translate[axis] = delta;
            cmd(
                "solid.move",
                json!({ "bodies": [body], "translate": translate }),
            )?;
            Ok(())
        };

    for (idx, slot) in slots.iter().enumerate() {
        let (body, stored) = {
            let c = &assembly.main_components[idx];
            let stored_val = if vertical {
                c.params
                    .get("start_z_mm")
                    .or_else(|| c.params.get("start_x_mm"))
            } else {
                c.params.get("start_x_mm")
            };
            (
                c.params
                    .get("body")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                stored_val.and_then(|v| v.as_f64()).unwrap_or(slot.start_mm),
            )
        };
        let delta = slot.start_mm - stored;
        if delta.abs() < 1e-6 {
            continue;
        }
        let Some(body) = body else {
            return Err(invalid(
                "assembly",
                format!("主构件 {} 没有记录 body，无法重排（请重新插入）", slot.id),
            ));
        };
        let axis = if vertical { 2usize } else { 0usize };
        let component = &assembly.main_components[idx].component;
        move_by(component, &body, delta, axis)?;
        let stored_key = if vertical { "start_z_mm" } else { "start_x_mm" };
        doc.assembly_mut().main_components[idx]
            .params
            .insert(stored_key.into(), json!(slot.start_mm));
        if vertical {
            doc.assembly_mut().main_components[idx]
                .params
                .insert("start_x_mm".into(), json!(slot.start_mm));
        }
        let axis_name = if vertical { "z_mm" } else { "x_mm" };
        moved.push(json!({ "id": slot.id, "d_mm": delta, axis_name: slot.start_mm }));
    }

    // 附属件跟随父件：目标位置由拓扑重新推导，位移 = 目标 − 已记（幂等）。
    // 卧式：axial_ref + axial_pos_mm → abs_x_mm；立式：elevation_datum + elevation_mm（或 axial_ref 兜底）→ abs_z_mm。
    for (idx, att) in assembly.attachments.iter().enumerate() {
        let Some(target) = topology::attachment_target(&assembly.orientation, att, &slots, &origin)
        else {
            continue;
        };
        let (body, stored) = if vertical {
            (
                att.params
                    .get("body")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                att.params
                    .get("abs_z_mm")
                    .or_else(|| att.params.get("abs_x_mm"))
                    .and_then(|v| v.as_f64()),
            )
        } else {
            (
                att.params
                    .get("body")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                att.params.get("abs_x_mm").and_then(|v| v.as_f64()),
            )
        };
        let (Some(body), Some(stored)) = (body, stored) else {
            continue;
        };
        let delta = target - stored;
        if delta.abs() < 1e-6 {
            continue;
        }
        let axis = if vertical { 2usize } else { 0usize };
        let component = att.component.as_deref().ok_or_else(|| {
            invalid(
                "assembly",
                format!("附属件 {} 没有记录组件，无法重排", att.id),
            )
        })?;
        move_by(component, &body, delta, axis)?;
        let stored_key = if vertical { "abs_z_mm" } else { "abs_x_mm" };
        doc.assembly_mut().attachments[idx]
            .params
            .insert(stored_key.into(), json!(target));
        if vertical {
            doc.assembly_mut().attachments[idx]
                .params
                .insert("abs_x_mm".into(), json!(target));
        }
        let axis_name = if vertical { "z_mm" } else { "x_mm" };
        moved.push(json!({ "id": att.id, "d_mm": delta, axis_name: target }));
    }

    let revision = if moved.is_empty() {
        doc.data_revision
    } else {
        store::save(&mut doc)?
    };
    // 重排后扫描未纳管构件与受管串联包络的轴向重叠（卧式 X / 立式 Z）：只报告，绝不移动/修改它们。
    let conflicts = crate::adopt::scan_conflicts(&slots, vertical)?;
    Ok(json!({
        "ok": true,
        "moved": moved,
        "conflicts": conflicts,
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

/// 新增一个 EHA 2:1 椭圆封头主构件（GB/T 25198-2023）。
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
    if !(200.0..=5000.0).contains(&di) {
        return Err(invalid(
            "diameter_mm",
            format!("折算内径 {di:.1} mm 超出 200 ~ 5000 mm 范围"),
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
    if !(15.0..=150.0).contains(&h2) {
        return Err(invalid(
            "straight_flange_mm",
            "直边高度 h2 需在 15 ~ 150 mm 之间",
        ));
    }
    let dir = input
        .direction
        .as_deref()
        .unwrap_or("+X")
        .to_ascii_uppercase();
    if dir != "+X" && dir != "-X" {
        return Err(invalid("direction", "朝向只能是 +X 或 -X"));
    }
    let sign = if dir == "-X" { -1.0 } else { 1.0 };
    let grade = input.material.as_deref().unwrap_or("Q345R");
    let host_material = catalog::host_material(grade)?;

    let mut doc = store::open(input.if_revision)?;
    let (cursor, previous) = main_insertion_point(&doc)?;
    let prev_id = previous.map(|component| component.id.clone());
    if dir == "-X" && prev_id.is_some() {
        return Err(invalid(
            "direction",
            "朝左(-X)的封头只能作为第一个主构件插入；请在空装配点上先插左封头，再插筒节",
        ));
    }

    // EHA 2:1：椭圆深度 = Di/4，总深度 H = Di/4 + 直边 h2。
    let depth = di / 4.0;
    let h_total = depth + h2;
    let start_mm = if dir == "-X" {
        cursor - h_total
    } else {
        cursor
    };
    let end_mm = if dir == "-X" {
        cursor
    } else {
        cursor + h_total
    };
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
    let preview = store::is_preview();
    if !preview {
        cmd(
            "material.assign",
            json!({ "bodies": [body], "material": host_material }),
        )?;
    }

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

    let (revision, _) = store::commit_or_preview(&mut doc)?;
    Ok(json!({
        "ok": true,
        "preview": preview,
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
struct SphereHeadInput {
    #[serde(default)]
    diameter_basis: Option<String>,
    diameter_mm: f64,
    nominal_thickness_mm: f64,
    #[serde(default)]
    straight_flange_mm: Option<f64>,
    #[serde(default)]
    direction: Option<String>,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    if_revision: Option<u64>,
}

/// 新增一个半球形封头主构件（GB/T 25198-2023 EHS）。
/// 总深度 = Di/2（半球）+ 直边 h2；截面画在 XY 平面绕 X 轴回转。
pub fn insert_spherical_head(raw: &Value) -> Result<Value, PluginError> {
    let input: SphereHeadInput = serde_json::from_value(raw.clone())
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
    if !(200.0..=5000.0).contains(&di) {
        return Err(invalid(
            "diameter_mm",
            format!("折算内径 {di:.1} mm 超出 200 ~ 5000 mm 范围"),
        ));
    }
    if !(2.0..=200.0).contains(&t) {
        return Err(invalid("nominal_thickness_mm", "壁厚需在 2 ~ 200 mm 之间"));
    }
    let h2 = input.straight_flange_mm.unwrap_or(25.0);
    if !(0.0..=150.0).contains(&h2) {
        return Err(invalid(
            "straight_flange_mm",
            "直边高度 h2 需在 0 ~ 150 mm 之间",
        ));
    }
    let dir = input
        .direction
        .as_deref()
        .unwrap_or("+X")
        .to_ascii_uppercase();
    if dir != "+X" && dir != "-X" {
        return Err(invalid("direction", "朝向只能是 +X 或 -X"));
    }
    let sign = if dir == "-X" { -1.0 } else { 1.0 };
    let grade = input.material.as_deref().unwrap_or("Q345R");
    let host_material = catalog::host_material(grade)?;

    let mut doc = store::open(input.if_revision)?;
    let (cursor, previous) = main_insertion_point(&doc)?;
    let prev_id = previous.map(|component| component.id.clone());
    if dir == "-X" && prev_id.is_some() {
        return Err(invalid(
            "direction",
            "朝左(-X)的封头只能作为第一个主构件插入；请在空装配点上先插左封头，再插筒节",
        ));
    }

    // 半球：内表面深度 = R_in；总深按内表面口径（与 EHA 的 di/4+h2 同口径），总深 = Di/2 + h2。
    let a = di / 2.0;
    let ao = a + t;
    let h_total = a + h2;
    let start_mm = if dir == "-X" {
        cursor - h_total
    } else {
        cursor
    };
    let end_mm = if dir == "-X" {
        cursor
    } else {
        cursor + h_total
    };
    let px = |x: f64| sgn(x, sign);

    let id = doc.next_id("head");
    control::progress(0.15, &format!("创建球形封头 {id}：EHS DN{di:.0} × δ{t:.0}"));
    let (_comp_id, comp_name, body) = create_component(&format!("HEAD_EHS_DN{di:.0}"))?;
    let sk = format!("Sk_Head_{_comp_id}");

    cmd("sketch.create", json!({ "plane": "XY", "name": sk }))?;
    // 端面环 → 外直边 → 外半球弧 → 球顶 → 内半球弧 → 内直边 → 闭合
    cmd(
        "sketch.line",
        json!({ "points": [[px(0.0), a], [px(0.0), ao], [px(h2), ao]] }),
    )?;
    cmd(
        "sketch.spline.control_point",
        json!({ "points": [
            [px(h2), ao],
            [px(h2 + KAPPA * ao), ao],
            [px(h2 + ao), KAPPA * ao],
            [px(h2 + ao), 0.0]
        ]}),
    )?;
    cmd(
        "sketch.line",
        json!({ "points": [[px(h2 + ao), 0.0], [px(h2 + a), 0.0]] }),
    )?;
    cmd(
        "sketch.spline.control_point",
        json!({ "points": [
            [px(h2 + a), 0.0],
            [px(h2 + a), KAPPA * a],
            [px(h2 + KAPPA * a), a],
            [px(h2), a]
        ]}),
    )?;
    cmd(
        "sketch.line",
        json!({ "points": [[px(h2), a], [px(0.0), a]] }),
    )?;
    cmd(
        "solid.revolve",
        json!({ "axis": "X", "angle": "360 deg", "profiles": "all", "body_name": body }),
    )?;
    let tangent_x = if dir == "-X" { end_mm } else { start_mm };
    if tangent_x.abs() > 1e-9 {
        cmd(
            "solid.move",
            json!({ "bodies": [body], "translate": [tangent_x, 0.0, 0.0] }),
        )?;
    }
    let preview = store::is_preview();
    if !preview {
        cmd(
            "material.assign",
            json!({ "bodies": [body], "material": host_material }),
        )?;
    }

    let mut params = Map::new();
    params.insert("standard".into(), json!("GB/T 25198-2023"));
    params.insert("head_type".into(), json!("EHS"));
    params.insert("diameter_basis".into(), json!(basis));
    params.insert("diameter_mm".into(), json!(input.diameter_mm));
    params.insert("nominal_thickness_mm".into(), json!(t));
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
            kind: "spherical_head".into(),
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

    let (revision, _) = store::commit_or_preview(&mut doc)?;
    Ok(json!({
        "ok": true,
        "preview": preview,
        "kind": "spherical_head",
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
struct FlatHeadInput {
    #[serde(default)]
    diameter_basis: Option<String>,
    diameter_mm: f64,
    thickness_mm: f64,
    #[serde(default)]
    shell_thickness_mm: Option<f64>,
    #[serde(default)]
    flat_head_type: Option<String>,
    #[serde(default)]
    facing: Option<String>,
    #[serde(default)]
    flange_od_mm: Option<f64>,
    #[serde(default)]
    bolt_circle_mm: Option<f64>,
    #[serde(default)]
    bolt_hole_mm: Option<f64>,
    #[serde(default)]
    bolt_count: Option<u32>,
    #[serde(default)]
    direction: Option<String>,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    if_revision: Option<u64>,
}

/// 新增一个平盖封头主构件（GB/T 150.3-2024 第 7 章：welded 焊接平盖 K=0.40 / flanged 翻边对接平盖 K=0.33 / bolted_blind 螺栓紧固法兰平盖 K=0.30）。
pub fn insert_flat_head(raw: &Value) -> Result<Value, PluginError> {
    let input: FlatHeadInput = serde_json::from_value(raw.clone())
        .map_err(|e| invalid("input", format!("参数解析失败：{e}")))?;
    let basis = input
        .diameter_basis
        .as_deref()
        .unwrap_or("ID")
        .to_ascii_uppercase();
    if basis != "ID" && basis != "OD" {
        return Err(invalid("diameter_basis", "直径基准只能是 ID 或 OD"));
    }
    let thk = input.thickness_mm;
    if !(4.0..=300.0).contains(&thk) {
        return Err(invalid("thickness_mm", "平盖厚度需在 4 ~ 300 mm 之间"));
    }
    let fh_type = input
        .flat_head_type
        .as_deref()
        .unwrap_or("welded")
        .trim()
        .to_ascii_lowercase();
    let k_factor: f64 = match fh_type.as_str() {
        "welded" => 0.40,
        "flanged" => 0.33,
        "bolted_blind" => 0.30,
        _ => {
            return Err(invalid(
                "flat_head_type",
                "平盖型式只能是 welded（焊接平盖 K=0.40）/ flanged（翻边对接平盖 K=0.33）/ bolted_blind（螺栓紧固平盖 K=0.30）",
            ));
        }
    };
    let dir = input
        .direction
        .as_deref()
        .unwrap_or("+X")
        .to_ascii_uppercase();
    if dir != "+X" && dir != "-X" {
        return Err(invalid("direction", "朝向只能是 +X 或 -X"));
    }
    let sign = if dir == "-X" { -1.0 } else { 1.0 };
    let grade = input.material.as_deref().unwrap_or("Q345R");
    let host_material = catalog::host_material(grade)?;

    let mut doc = store::open(input.if_revision)?;
    let (cursor, previous) = main_insertion_point(&doc)?;
    let inherited_shell_t = previous
        .and_then(|c| c.params.get("nominal_thickness_mm").and_then(Value::as_f64))
        .unwrap_or(0.0);
    let prev_id = previous.map(|component| component.id.clone());
    if dir == "-X" && prev_id.is_some() {
        return Err(invalid(
            "direction",
            "朝左(-X)的封头只能作为第一个主构件插入；请在空装配点上先插左封头，再插筒节",
        ));
    }
    let shell_t = input
        .shell_thickness_mm
        .unwrap_or(inherited_shell_t)
        .max(0.0);
    let (di, shell_outer_r) = if basis == "OD" {
        (input.diameter_mm - 2.0 * shell_t, input.diameter_mm / 2.0)
    } else {
        (input.diameter_mm, input.diameter_mm / 2.0 + shell_t)
    };
    if !(150.0..=5000.0).contains(&di) {
        return Err(invalid(
            "diameter_mm",
            format!("折算内径 {di:.1} mm 超出 150 ~ 5000 mm 范围"),
        ));
    }

    let flange_step_h = if fh_type == "flanged" {
        (3.0 * shell_t.max(10.0)).clamp(25.0, 60.0)
    } else {
        0.0
    };
    let total_len = thk + flange_step_h;
    let start_mm = if dir == "-X" { cursor - total_len } else { cursor };
    let end_mm = if dir == "-X" { cursor } else { cursor + total_len };
    let base = if dir == "-X" { end_mm } else { start_mm };

    let outer_r = if fh_type == "bolted_blind" {
        input
            .flange_od_mm
            .map(|d| d * 0.5)
            .unwrap_or_else(|| shell_outer_r + (di * 0.06).clamp(55.0, 120.0))
    } else {
        shell_outer_r
    };
    let bolt_circle_mm = input
        .bolt_circle_mm
        .unwrap_or_else(|| 2.0 * (shell_outer_r + (outer_r - shell_outer_r) * 0.55));
    let bolt_hole_mm = input
        .bolt_hole_mm
        .unwrap_or_else(|| if di <= 600.0 { 22.0 } else if di <= 1200.0 { 26.0 } else { 33.0 });
    let bolt_count = input.bolt_count.unwrap_or_else(|| {
        if fh_type == "bolted_blind" {
            ((std::f64::consts::PI * bolt_circle_mm / 130.0).round() as u32)
                .clamp(8, 64)
                / 4
                * 4
        } else {
            0
        }
    });
    let facing = input
        .facing
        .as_deref()
        .unwrap_or("RF")
        .trim()
        .to_ascii_uppercase();

    let id = doc.next_id("head");
    control::progress(
        0.15,
        &format!("创建平盖封头 {id}：{fh_type} DN{di:.0} × δ{thk:.0} (K={k_factor:.2})"),
    );
    let (comp_id, comp_name, body) = create_component(&format!("HEAD_FLAT_DN{di:.0}"))?;
    let preview = store::is_preview();
    if fh_type == "flanged" {
        // 翻边对接平盖：直边短节 + 外平盖板
        cmd(
            "solid.cylinder",
            json!({
                "radius": shell_outer_r,
                "height": total_len,
                "base": [base, 0.0, 0.0],
                "axis": [sign, 0.0, 0.0],
                "operation": "new",
                "body_name": body,
            }),
        )?;
        if !preview && flange_step_h > 1.0 {
            cmd(
                "solid.cylinder",
                json!({
                    "radius": di * 0.5,
                    "height": flange_step_h + 2.0,
                    "base": [base - sign * 2.0, 0.0, 0.0],
                    "axis": [sign, 0.0, 0.0],
                    "operation": "cut",
                    "targets": [body],
                }),
            )?;
        }
    } else {
        cmd(
            "solid.cylinder",
            json!({
                "radius": outer_r,
                "height": thk,
                "base": [base, 0.0, 0.0],
                "axis": [sign, 0.0, 0.0],
                "operation": "new",
                "body_name": body,
            }),
        )?;
        if !preview && fh_type == "bolted_blind" {
            // 内侧密封面台阶（RF / MFM / TG）
            let face_h = match facing.as_str() {
                "MFM" | "M" | "FM" => 5.0,
                "TG" | "T" => 6.0,
                "FF" => 0.0,
                _ => 3.0,
            };
            if face_h > 0.5 {
                let face_r = (shell_outer_r + (bolt_circle_mm * 0.5 - shell_outer_r) * 0.45)
                    .min(bolt_circle_mm * 0.5 - bolt_hole_mm);
                let rf_b = format!("{body}_rf");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": face_r.max(di * 0.5 + 15.0),
                        "height": face_h + 1.0,
                        "base": [base + sign * 1.0, 0.0, 0.0],
                        "axis": [-sign, 0.0, 0.0],
                        "operation": "new",
                        "body_name": rf_b,
                    }),
                )?;
                cmd(
                    "solid.combine",
                    json!({
                        "target": body,
                        "tools": [rf_b],
                        "operation": "join",
                        "keep_tools": false,
                    }),
                )?;
            }
            // 螺栓孔圆周阵列（2 次调用）
            if bolt_count > 0 {
                cut_bolt_circle_pattern(
                    &body,
                    &format!("FH_{comp_id}"),
                    [base, 0.0, 0.0],
                    [sign, 0.0, 0.0],
                    [0.0, 1.0, 0.0],
                    [0.0, 0.0, 1.0],
                    bolt_circle_mm * 0.5,
                    bolt_hole_mm * 0.5,
                    -10.0,
                    thk + 20.0,
                    bolt_count,
                    true,
                )?;
            }
        }
    }
    if !preview {
        cmd(
            "material.assign",
            json!({ "bodies": [body], "material": host_material }),
        )?;
    }

    let mut params = Map::new();
    params.insert("standard".into(), json!("GB/T 150.3-2024"));
    params.insert("head_type".into(), json!("FLAT"));
    params.insert("flat_head_type".into(), json!(fh_type));
    params.insert("k_factor".into(), json!(k_factor));
    if fh_type == "bolted_blind" {
        params.insert("facing".into(), json!(facing));
        params.insert("flange_od_mm".into(), json!(outer_r * 2.0));
        params.insert("bolt_circle_mm".into(), json!(bolt_circle_mm));
        params.insert("bolt_hole_mm".into(), json!(bolt_hole_mm));
        params.insert("bolt_count".into(), json!(bolt_count));
    }
    params.insert("diameter_basis".into(), json!(basis));
    params.insert("diameter_mm".into(), json!(input.diameter_mm));
    params.insert("thickness_mm".into(), json!(thk));
    params.insert("total_depth_mm".into(), json!(total_len));
    params.insert("direction".into(), json!(dir));
    params.insert("material".into(), json!(grade));
    params.insert("body".into(), json!(body));
    params.insert("component_name".into(), json!(comp_name));
    params.insert("start_x_mm".into(), json!(start_mm));

    {
        let assembly = doc.assembly_mut();
        assembly.main_components.push(MainComponent {
            id: id.clone(),
            kind: "flat_head".into(),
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

    let (revision, _) = store::commit_or_preview(&mut doc)?;
    Ok(json!({
        "ok": true,
        "preview": preview,
        "kind": "flat_head",
        "id": id,
        "component": comp_name,
        "body": body,
        "start_mm": start_mm,
        "end_mm": end_mm,
        "data_revision": revision,
    }))
}

#[derive(Debug, Deserialize)]
struct DishedHeadInput {
    #[serde(default)]
    diameter_basis: Option<String>,
    diameter_mm: f64,
    nominal_thickness_mm: f64,
    #[serde(default)]
    crown_radius_mm: Option<f64>,
    #[serde(default)]
    knuckle_radius_mm: Option<f64>,
    #[serde(default)]
    straight_flange_mm: Option<f64>,
    #[serde(default)]
    direction: Option<String>,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    if_revision: Option<u64>,
}

/// 新增一个碟形封头主构件（GB/T 25198-2023 THA/THB）：Ri = Di（默认），r = 0.10·Di（默认）。
pub fn insert_dished_head(raw: &Value) -> Result<Value, PluginError> {
    let input: DishedHeadInput = serde_json::from_value(raw.clone())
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
    if !(200.0..=5000.0).contains(&di) {
        return Err(invalid(
            "diameter_mm",
            format!("折算内径 {di:.1} mm 超出 200 ~ 5000 mm 范围"),
        ));
    }
    if !(2.0..=200.0).contains(&t) {
        return Err(invalid("nominal_thickness_mm", "壁厚需在 2 ~ 200 mm 之间"));
    }
    let ri = input.crown_radius_mm.unwrap_or(di);
    let r_k = input.knuckle_radius_mm.unwrap_or(0.10 * di);
    if ri < di * 0.7 || ri > di * 1.2 {
        return Err(invalid(
            "crown_radius_mm",
            "球面半径 Ri 需在 0.7·Di ~ 1.2·Di 之间",
        ));
    }
    if r_k < 0.06 * di || r_k > 0.25 * di {
        return Err(invalid(
            "knuckle_radius_mm",
            "过渡转角半径 r 需在 0.06·Di ~ 0.25·Di 之间",
        ));
    }
    let default_h2 = if di < 200.0 {
        15.0
    } else if di <= 2000.0 {
        25.0
    } else {
        40.0
    };
    let h2 = input.straight_flange_mm.unwrap_or(default_h2);
    if !(0.0..=150.0).contains(&h2) {
        return Err(invalid(
            "straight_flange_mm",
            "直边高度 h2 需在 0 ~ 150 mm 之间",
        ));
    }
    let dir = input
        .direction
        .as_deref()
        .unwrap_or("+X")
        .to_ascii_uppercase();
    if dir != "+X" && dir != "-X" {
        return Err(invalid("direction", "朝向只能是 +X 或 -X"));
    }
    let sign = if dir == "-X" { -1.0 } else { 1.0 };
    let grade = input.material.as_deref().unwrap_or("Q345R");
    let host_material = catalog::host_material(grade)?;

    let mut doc = store::open(input.if_revision)?;
    let (cursor, previous) = main_insertion_point(&doc)?;
    let prev_id = previous.map(|component| component.id.clone());
    if dir == "-X" && prev_id.is_some() {
        return Err(invalid(
            "direction",
            "朝左(-X)的封头只能作为第一个主构件插入",
        ));
    }

    let cos_t = ((di / 2.0 - r_k) / (ri - r_k)).clamp(-1.0, 1.0);
    let theta = cos_t.acos();
    let hi = ri - (ri - r_k) * theta.sin();
    let h_total = hi + h2;
    let start_mm = if dir == "-X" {
        cursor - h_total
    } else {
        cursor
    };
    let end_mm = if dir == "-X" {
        cursor
    } else {
        cursor + h_total
    };
    let px = |x: f64| sgn(x, sign);

    let id = doc.next_id("head");
    control::progress(0.15, &format!("创建碟形封头 {id}：THA DN{di:.0} × δ{t:.0}"));
    let (_comp_id, comp_name, body) = create_component(&format!("HEAD_THA_DN{di:.0}"))?;
    let sk = format!("Sk_Dished_{_comp_id}");

    // 过渡圆弧与球冠圆弧各用三次贝塞尔近似（与 EHA/EHS 同样的控制点写法），
    // 保证两段都是精确的圆弧近似；回转后表面连续，不会有多段线的同心环面。
    let yc_k = di / 2.0 - r_k;
    let xc_k = h2;
    let xc_s = h2 + hi - ri;

    // 圆弧参数：x = cx + r·sin(a)，y = cy + r·cos(a)；a1 < a0 时反向走。
    // 三次贝塞尔的切线长取 (4/3)·r·tan(Δ/4)，这是圆的常用近似。
    let arc = |cx: f64, cy: f64, r: f64, a0: f64, a1: f64| -> Vec<[f64; 2]> {
        let way = if a1 >= a0 { 1.0 } else { -1.0 };
        let handle = (4.0 / 3.0) * r * ((a1 - a0).abs() / 4.0).tan();
        let point = |a: f64| [cx + r * a.sin(), cy + r * a.cos()];
        let tangent = |a: f64| [a.cos(), -a.sin()];
        let p0 = point(a0);
        let p3 = point(a1);
        let t0 = tangent(a0);
        let t1 = tangent(a1);
        [
            p0,
            [p0[0] + way * handle * t0[0], p0[1] + way * handle * t0[1]],
            [p3[0] - way * handle * t1[0], p3[1] - way * handle * t1[1]],
            p3,
        ]
        .into_iter()
        .map(|p| [px(p[0]), p[1]])
        .collect()
    };

    let half = std::f64::consts::FRAC_PI_2;
    cmd("sketch.create", json!({ "plane": "XY", "name": sk }))?;
    cmd(
        "sketch.line",
        json!({ "points": [[px(0.0), di / 2.0], [px(0.0), di / 2.0 + t], [px(h2), di / 2.0 + t]] }),
    )?;
    cmd(
        "sketch.spline.control_point",
        json!({ "points": arc(xc_k, yc_k, r_k + t, 0.0, theta) }),
    )?;
    cmd(
        "sketch.spline.control_point",
        json!({ "points": arc(xc_s, 0.0, ri + t, theta, half) }),
    )?;
    cmd(
        "sketch.line",
        json!({ "points": [[px(h2 + hi + t), 0.0], [px(h2 + hi), 0.0]] }),
    )?;
    cmd(
        "sketch.spline.control_point",
        json!({ "points": arc(xc_s, 0.0, ri, half, theta) }),
    )?;
    cmd(
        "sketch.spline.control_point",
        json!({ "points": arc(xc_k, yc_k, r_k, theta, 0.0) }),
    )?;
    cmd(
        "sketch.line",
        json!({ "points": [[px(h2), di / 2.0], [px(0.0), di / 2.0]] }),
    )?;
    cmd(
        "solid.revolve",
        json!({ "axis": "X", "angle": "360 deg", "profiles": "all", "body_name": body }),
    )?;
    // 回转体绕自身轴转 90° 不改变形状，只把 seam 移到背面，默认视角就看不到那条径向线。
    cmd(
        "solid.move",
        json!({ "bodies": [body], "axis": [1.0, 0.0, 0.0], "angle": "90 deg", "origin": [0.0, 0.0, 0.0] }),
    )?;

    let tangent_x = if dir == "-X" { end_mm } else { start_mm };
    if tangent_x.abs() > 1e-9 {
        cmd(
            "solid.move",
            json!({ "bodies": [body], "translate": [tangent_x, 0.0, 0.0] }),
        )?;
    }
    let preview = store::is_preview();
    if !preview {
        cmd(
            "material.assign",
            json!({ "bodies": [body], "material": host_material }),
        )?;
    }

    let mut params = Map::new();
    params.insert("standard".into(), json!("GB/T 25198-2023"));
    params.insert(
        "head_type".into(),
        json!(if basis == "OD" { "THB" } else { "THA" }),
    );
    params.insert("diameter_basis".into(), json!(basis));
    params.insert("diameter_mm".into(), json!(input.diameter_mm));
    params.insert("nominal_thickness_mm".into(), json!(t));
    params.insert("crown_radius_mm".into(), json!(ri));
    params.insert("knuckle_radius_mm".into(), json!(r_k));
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
            kind: "dished_head".into(),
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

    let (revision, _) = store::commit_or_preview(&mut doc)?;
    Ok(json!({
        "ok": true,
        "preview": preview,
        "kind": "dished_head",
        "id": id,
        "component": comp_name,
        "body": body,
        "start_mm": start_mm,
        "end_mm": end_mm,
        "total_depth_mm": (h_total * 100.0).round() / 100.0,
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
    #[serde(default)]
    axial_pos_mm: Option<f64>,
    #[serde(default)]
    axial_ref: Option<String>,
    #[serde(default)]
    radial_offset_mm: Option<f64>,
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
    with_flange: Option<bool>,
    #[serde(default)]
    with_blind: Option<bool>,
    #[serde(default)]
    with_gusset: Option<bool>,
    #[serde(default)]
    with_bolt_holes: Option<bool>,
    #[serde(default)]
    forged_neck: Option<bool>,
    #[serde(default)]
    cut_opening: Option<bool>,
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

/// 立式方位角 → 径向单位向量：沿 -Z 看（俯视），0° 为 +Y，顺时针 → 90° 落 +X。
/// 与 Schema `angle_convention.vertical`（view=-Z, zero=+Y, cw）一致。
pub fn radial_dir_vertical(angle_deg: f64) -> [f64; 3] {
    let a = angle_deg.to_radians();
    [a.sin(), a.cos(), 0.0]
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

/// 新增一个管口（支持 DN15~800、筒节径向或封头轴向/偏心、欧标 HG/T 20592-2009 与美标 HG/T 20615 法兰、盲板与小管口筋板）。
pub fn insert_nozzle(raw: &Value) -> Result<Value, PluginError> {
    let input: NozzleInput = serde_json::from_value(raw.clone())
        .map_err(|e| invalid("input", format!("参数解析失败：{e}")))?;

    if !(15.0..=800.0).contains(&input.dn) {
        return Err(invalid("dn", "管口 DN 支持 15 ~ 800"));
    }
    if !(0.0..360.0).contains(&input.angle_deg) {
        return Err(invalid("angle_deg", "方位角需在 0° ~ 360° 之间"));
    }
    let series = input
        .pipe_series
        .as_deref()
        .unwrap_or("A")
        .to_ascii_uppercase();
    if series != "A" && series != "B" {
        return Err(invalid(
            "pipe_series",
            "接管系列只能是 A（英制）或 B（公制）",
        ));
    }
    let od = match input.pipe_od_mm {
        Some(v) => v,
        None => catalog::pipe_od(input.dn, &series).ok_or_else(|| {
            invalid(
                "pipe_od_mm",
                format!(
                    "DN{} 不在 {series} 系列标准表中，请显式填写接管外径",
                    input.dn
                ),
            )
        })?,
    };
    let wall = input.pipe_thickness_mm.unwrap_or(6.0);
    if !(1.0..od / 2.0).contains(&wall) {
        return Err(invalid(
            "pipe_thickness_mm",
            "接管壁厚需大于 1 mm 且小于外半径",
        ));
    }
    let projection = input.projection_mm.unwrap_or(200.0);
    if !(50.0..=2000.0).contains(&projection) {
        return Err(invalid("projection_mm", "外伸长度需在 50 ~ 2000 mm 之间"));
    }
    let inner = input.inner_protrusion_mm.unwrap_or(0.0);
    if !(0.0..=500.0).contains(&inner) {
        return Err(invalid(
            "inner_protrusion_mm",
            "内伸长度需在 0 ~ 500 mm 之间",
        ));
    }
    let projection_from = input
        .projection_from
        .as_deref()
        .unwrap_or("shell_od")
        .to_ascii_lowercase();
    if projection_from != "shell_od" && projection_from != "flange_face" {
        return Err(invalid(
            "projection_from",
            "外伸基准只能是 shell_od 或 flange_face",
        ));
    }
    let grade = input.material.as_deref().unwrap_or("S30408");
    let host_material = catalog::host_material(grade)?;

    let flg_std = input
        .flange_standard
        .clone()
        .unwrap_or_else(|| "HG/T 20592-2009".into());
    let rating = input
        .pressure_rating
        .clone()
        .unwrap_or_else(|| "PN16".into());
    let flg_type = input.flange_type.clone().unwrap_or_else(|| "WN".into());
    let facing = input.facing.clone().unwrap_or_else(|| "RF".into());
    let with_flange = input.with_flange.unwrap_or(true);
    let with_blind = input.with_blind.unwrap_or(false) || flg_type.eq_ignore_ascii_case("BL");
    let with_gusset = input.with_gusset.unwrap_or(false);
    let with_bolt_holes = input.with_bolt_holes.unwrap_or(true);
    let flg_type_u = flg_type.trim().to_ascii_uppercase();
    let is_forged_neck = input.forged_neck.unwrap_or(false)
        || flg_type_u == "FORGED_NECK"
        || flg_type_u == "04-1484"
        || flg_type_u == "LWN";
    let flg_lookup_type = if flg_type_u == "FORGED_NECK" || flg_type_u == "04-1484" {
        "WN"
    } else {
        flg_type.as_str()
    };
    let cut_opening = input.cut_opening.unwrap_or(false);
    if with_flange {
        catalog::validate_pipe_flange_combo(&flg_std, flg_lookup_type, &rating, input.dn)
            .map_err(|msg| invalid("flange_type", msg))?;
    }
    let flg = catalog::flange_dims_by_type(&flg_std, flg_lookup_type, &rating, input.dn, od);

    let mut doc = store::open(input.if_revision)?;
    let (parent, _) = resolve_parent(
        &doc,
        &input.parent_id,
        &[
            "shell",
            "elliptical_head",
            "spherical_head",
            "dished_head",
            "flat_head",
            "cone",
        ],
        "管口支持挂在筒节（shell）、封头（elliptical/spherical/dished/flat）或锥段（cone）上",
    )?;
    let parent_body = parent.body.clone();
    let di = parent.di_mm;
    let t = parent.thickness_mm;

    let axial_ref = input.axial_ref.as_deref().unwrap_or("left_tl").to_string();

    let (surface, start, length, d, x_abs, axial_pos_stored) =
        if parent.kind == "shell" || parent.kind == "cone" {
            let pos = input.axial_pos_mm.ok_or_else(|| {
                invalid("axial_pos_mm", "筒节/锥段管口必须填写轴向位置 axial_pos_mm")
            })?;
            let x_abs = resolve_axial_x(&parent.slot, &axial_ref, pos, "父件")?;
            let local_di = if parent.kind == "cone" {
                let frac = if parent.direction.eq_ignore_ascii_case("-X") {
                    (parent.slot.end_mm() - x_abs) / parent.slot.length_mm.max(1.0)
                } else {
                    (x_abs - parent.slot.start_mm) / parent.slot.length_mm.max(1.0)
                }
                .clamp(0.0, 1.0);
                parent.cone_large_di_mm + (parent.cone_small_di_mm - parent.cone_large_di_mm) * frac
            } else {
                di
            };
            let (surface, start, length) =
                nozzle_geometry(x_abs, local_di, t, input.angle_deg, inner, projection);
            (
                surface,
                start,
                length,
                radial_dir(input.angle_deg),
                x_abs,
                pos,
            )
        } else {
            if axial_ref != "left_tl" && axial_ref != "right_tl" {
                return Err(invalid("axial_ref", "轴向基准只能是 left_tl 或 right_tl"));
            }
            let offset = input.radial_offset_mm.unwrap_or(0.0);
            let r_max = (di / 2.0 - od / 2.0 - 15.0).max(0.0);
            if offset < 0.0 || offset > r_max {
                return Err(invalid(
                    "radial_offset_mm",
                    format!("封头偏心距需在 0 ~ {r_max:.1} mm 之间"),
                ));
            }
            let sign = if parent.direction.eq_ignore_ascii_case("-X") {
                -1.0
            } else {
                1.0
            };
            let d_rad = radial_dir(input.angle_deg);
            let x_surf = head_outer_surface_x(&parent, offset);
            let surface = [x_surf, d_rad[1] * offset, d_rad[2] * offset];
            let axis = [sign, 0.0, 0.0];
            let start = [surface[0] - axis[0] * inner, surface[1], surface[2]];
            (surface, start, projection + inner, axis, x_surf, 0.0)
        };

    // 提前确定密封面凸台伸出高度，使 projection_from == "flange_face" 精确计入密封面总长
    let face_u = facing.to_ascii_uppercase();
    let face_protrusion =
        if !with_flange || with_blind || face_u == "FF" || face_u == "FM" || face_u == "TG" {
            0.0
        } else if face_u == "RF" {
            flg.rf_height_mm
        } else if face_u == "RJ" {
            catalog::rj_facing_dims(&rating, input.dn)
                .map(|(_, h)| h)
                .unwrap_or(6.35)
        } else if face_u == "M" || face_u == "T" {
            catalog::facing_dims(&rating, input.dn)
                .map(|(_, f2, f3)| if face_u == "M" { f2 } else { f3 })
                .unwrap_or(0.0)
        } else {
            0.0
        };

    let id = doc.next_id("nozzle");
    let tag = input.tag.clone().unwrap_or_else(|| {
        format!(
            "N{}",
            doc.assembly().map(|a| a.attachments.len() + 1).unwrap_or(1)
        )
    });
    control::progress(
        0.2,
        &format!("创建管口 {tag}：DN{} ∠{:.0}°", input.dn, input.angle_deg),
    );

    let preview = store::is_preview();
    let (_comp_id, comp_name, body) = create_component(&format!("NOZZLE_{tag}_DN{:.0}", input.dn))?;
    let neck_len = if with_flange {
        let deduct = if projection_from == "flange_face" {
            flg.thickness_mm + face_protrusion
        } else {
            flg.thickness_mm
        };
        (length - deduct).max(30.0)
    } else {
        length
    };
    let pt_from_start = |dist: f64| {
        [
            start[0] + d[0] * dist,
            start[1] + d[1] * dist,
            start[2] + d[2] * dist,
        ]
    };

    let forged_spec = if is_forged_neck {
        Some(crate::vcad_forging_data::lookup_or_derive(input.dn, od, wall, neck_len))
    } else {
        None
    };
    if let Some(fs) = forged_spec {
        // NB/T 47008-2017 (04-1484) 整体补强锻件接管：大端补强圆柱 + 45° 锥过渡段 + 小端对接段
        let r_big = fs.large_end_od_mm * 0.5;
        let r_sml = fs.small_end_od_mm * 0.5;
        let h_sml = fs.small_end_height_mm.min(neck_len * 0.3);
        let taper_rad = fs.taper_angle_deg.clamp(15.0, 75.0).to_radians();
        let h_cone = ((r_big - r_sml).max(4.0) / taper_rad.tan()).min((neck_len - h_sml) * 0.45);
        let h_big = (neck_len - h_sml - h_cone).max(20.0);
        cmd(
            "solid.cylinder",
            json!({
                "radius": r_big,
                "height": h_big + 1.0,
                "base": start,
                "axis": d,
                "operation": "new",
                "body_name": body,
            }),
        )?;
        if !preview {
            cmd(
                "solid.cone",
                json!({
                    "radius": r_big,
                    "top_radius": r_sml,
                    "height": h_cone + 1.0,
                    "base": pt_from_start(h_big),
                    "axis": d,
                    "operation": "join",
                    "targets": [body],
                }),
            )?;
            cmd(
                "solid.cylinder",
                json!({
                    "radius": r_sml,
                    "height": h_sml + if with_flange { 1.0 } else { 0.0 },
                    "base": pt_from_start(h_big + h_cone),
                    "axis": d,
                    "operation": "join",
                    "targets": [body],
                }),
            )?;
            cmd(
                "solid.cylinder",
                json!({
                    "radius": (fs.inner_diameter_mm * 0.5).max(6.0),
                    "height": neck_len + 20.0,
                    "base": pt_from_start(-10.0),
                    "axis": d,
                    "operation": "cut",
                    "targets": [body],
                }),
            )?;
        }
    } else {
        cmd(
            "solid.cylinder",
            json!({
                "radius": od / 2.0,
                "height": neck_len + if with_flange { 1.0 } else { 0.0 },
                "base": start,
                "axis": d,
                "operation": "new",
                "body_name": body,
            }),
        )?;
    }
    if !preview {
        if forged_spec.is_none() {
            cmd(
                "solid.cylinder",
                json!({
                    "radius": od / 2.0 - wall,
                    "height": neck_len + 20.0,
                    "base": pt_from_start(-10.0),
                    "axis": d,
                    "operation": "cut",
                    "targets": [body],
                }),
            )?;
        }

        let ref_v = if d[0].abs() < 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let u_raw = [
            d[1] * ref_v[2] - d[2] * ref_v[1],
            d[2] * ref_v[0] - d[0] * ref_v[2],
            d[0] * ref_v[1] - d[1] * ref_v[0],
        ];
        let u_len = (u_raw[0] * u_raw[0] + u_raw[1] * u_raw[1] + u_raw[2] * u_raw[2])
            .sqrt()
            .max(1e-9);
        let u = [u_raw[0] / u_len, u_raw[1] / u_len, u_raw[2] / u_len];
        let v = [
            d[1] * u[2] - d[2] * u[1],
            d[2] * u[0] - d[0] * u[2],
            d[0] * u[1] - d[1] * u[0],
        ];

        if with_flange {
            // 按法兰型式精确区分颈部几何：WN/LWN 锥颈；SO/SW 直/阶梯颈；PL 无颈
            if flg.hub_height_mm > 1.0
                && !flg_lookup_type.eq_ignore_ascii_case("PL")
                && neck_len > flg.hub_height_mm + 10.0
            {
                let ft_u = flg_lookup_type.to_ascii_uppercase();
                let hub_r = (flg.hub_od_mm * 0.5).max(od * 0.5 + 4.0);
                if ft_u == "SO" || ft_u == "SW" {
                    // 带颈平焊 SO / 承插焊 SW：短直筒/微锥台阶颈
                    let step_h = if ft_u == "SW" {
                        (flg.hub_height_mm * 0.85).max(10.0)
                    } else {
                        flg.hub_height_mm
                    };
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": hub_r,
                            "height": step_h,
                            "base": pt_from_start(neck_len - step_h),
                            "axis": d,
                            "operation": "join",
                            "targets": [body],
                        }),
                    )?;
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": od / 2.0 - wall,
                            "height": step_h + 20.0,
                            "base": pt_from_start(neck_len - step_h - 10.0),
                            "axis": d,
                            "operation": "cut",
                            "targets": [body],
                        }),
                    )?;
                } else {
                    // HG/T 20592-2009 / HG/T 20615-2009 WN/LWN/IF 锥颈：接管外径 → 法兰背 hub_od
                    cmd(
                        "solid.cone",
                        json!({
                            "radius": od / 2.0,
                            "top_radius": hub_r,
                            "height": flg.hub_height_mm,
                            "base": pt_from_start(neck_len - flg.hub_height_mm),
                            "axis": d,
                            "operation": "join",
                            "targets": [body],
                        }),
                    )?;
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": od / 2.0 - wall,
                            "height": flg.hub_height_mm + 20.0,
                            "base": pt_from_start(neck_len - flg.hub_height_mm - 10.0),
                            "axis": d,
                            "operation": "cut",
                            "targets": [body],
                        }),
                    )?;
                }
            }

            let flg_body = format!("{body}_flg");
            cmd(
                "solid.cylinder",
                json!({
                    "radius": flg.od_mm / 2.0,
                    "height": flg.thickness_mm,
                    "base": pt_from_start(neck_len),
                    "axis": d,
                    "operation": "new",
                    "body_name": flg_body,
                }),
            )?;
            // 密封面几何（HG/T 20592-2009 表 3.2.5-1）：
            // RF 突面凸台 / M 凸面凸台 / T 榫面凸台 → join；FM 凹面 / TG 槽面 → 在法兰面切凹坑。
            // FF 全平面不加工。f1=2.0（RF）；M/FM 用 f2、T/TG 用 f3（catalog::facing_dims）。
            if !with_blind && face_u != "FF" {
                let (face_d, face_f) = if face_u == "RF" {
                    (flg.rf_od_mm, flg.rf_height_mm)
                } else if face_u == "RJ" {
                    catalog::rj_facing_dims(&rating, input.dn).unwrap_or((flg.rf_od_mm, 6.35))
                } else if matches!(face_u.as_str(), "M" | "FM" | "T" | "TG") {
                    let (std_d, f2, f3) = catalog::facing_dims(&rating, input.dn).ok_or_else(|| {
                        invalid(
                            "facing",
                            format!("DN{:.0} ({rating}) 的 {facing} 密封面尺寸不在 HG/T 20592-2009 表 3.2.5-1 覆盖范围", input.dn),
                        )
                    })?;
                    let f = if face_u == "M" || face_u == "FM" {
                        f2
                    } else {
                        f3
                    };
                    (std_d, f)
                } else {
                    return Err(invalid(
                        "facing",
                        format!("密封面 {facing} 不支持；可选 RF/FF/M/FM/T/TG/RJ"),
                    ));
                };
                if face_u == "RF" || face_u == "M" || face_u == "T" || face_u == "RJ" {
                    let boss_body = format!("{body}_face");
                    // 往法兰盘内嵌 0.5 mm 保证布尔并集重叠，同时总高度加 0.5 mm 保持真实伸出高度 = face_f
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": face_d / 2.0,
                            "height": face_f + 0.5,
                            "base": pt_from_start(neck_len + flg.thickness_mm - 0.5),
                            "axis": d,
                            "operation": "new",
                            "body_name": boss_body,
                        }),
                    )?;
                    cmd(
                        "solid.combine",
                        json!({
                            "target": flg_body,
                            "tools": [boss_body],
                            "operation": "join",
                            "keep_tools": false,
                        }),
                    )?;
                } else if face_u == "FM" || face_u == "TG" {
                    // 凹坑：在法兰面往内挖 face_f 深的圆盘（[face−f, face]）
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": face_d / 2.0,
                            "height": face_f,
                            "base": pt_from_start(neck_len + flg.thickness_mm - face_f),
                            "axis": d,
                            "operation": "cut",
                            "targets": [flg_body],
                        }),
                    )?;
                }
            }
            if !with_blind {
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": od / 2.0 - wall,
                        "height": flg.thickness_mm + flg.rf_height_mm + 20.0,
                        "base": pt_from_start(neck_len - 10.0),
                        "axis": d,
                        "operation": "cut",
                        "targets": [flg_body],
                    }),
                )?;
            }
            if with_bolt_holes && flg.bolt_count > 0 {
                cut_bolt_circle_pattern(
                    &flg_body,
                    &flg_body,
                    start,
                    d,
                    u,
                    v,
                    flg.bolt_circle_mm / 2.0,
                    flg.bolt_hole_mm / 2.0,
                    neck_len - 10.0,
                    flg.thickness_mm + 25.0,
                    flg.bolt_count,
                    true,
                )?;
            }
            cmd(
                "solid.combine",
                json!({
                    "target": body,
                    "tools": [flg_body],
                    "operation": "join",
                    "keep_tools": false,
                }),
            )?;
        }

        if with_blind {
            let bl_body = format!("{body}_bl");
            let bl_thk = (flg.thickness_mm * 0.9).max(14.0).round();
            let gsk_thk = 3.0;
            let gsk_z0 = neck_len + flg.thickness_mm;
            let bl_z0 = gsk_z0 + gsk_thk;
            // 1) HG/T 20610-2009 / HG/T 20631-2009 金属缠绕垫片实体环
            let gsk_body = format!("{body}_gsk");
            let gsk_r = (flg.rf_od_mm * 0.5).max(od * 0.5 + 4.0);
            cmd(
                "solid.cylinder",
                json!({
                    "radius": gsk_r,
                    "height": gsk_thk + 0.4,
                    "base": pt_from_start(gsk_z0 - 0.2),
                    "axis": d,
                    "operation": "new",
                    "body_name": gsk_body,
                }),
            )?;
            cmd(
                "solid.cylinder",
                json!({
                    "radius": (od - 2.0 * wall).max(6.0) * 0.5,
                    "height": gsk_thk + 6.0,
                    "base": pt_from_start(gsk_z0 - 3.0),
                    "axis": d,
                    "operation": "cut",
                    "targets": [gsk_body],
                }),
            )?;
            // 2) 盲板法兰盖
            cmd(
                "solid.cylinder",
                json!({
                    "radius": flg.od_mm / 2.0,
                    "height": bl_thk,
                    "base": pt_from_start(bl_z0),
                    "axis": d,
                    "operation": "new",
                    "body_name": bl_body,
                }),
            )?;
            if with_bolt_holes && flg.bolt_count > 0 {
                cut_bolt_circle_pattern(
                    &bl_body,
                    &bl_body,
                    start,
                    d,
                    u,
                    v,
                    flg.bolt_circle_mm / 2.0,
                    flg.bolt_hole_mm / 2.0,
                    bl_z0 - 10.0,
                    bl_thk + 20.0,
                    flg.bolt_count,
                    true,
                )?;
            }
            let mut bl_tools = vec![gsk_body, bl_body];
            // 3) HG/T 20613-2009 / HG/T 20634-2009 全螺纹螺柱 + 双螺母（1 颗种子 + solid.pattern.circular，仅 4 次调用）
            if with_bolt_holes && flg.bolt_count > 0 {
                let r_bc = flg.bolt_circle_mm * 0.5;
                let bolt_r = ((flg.bolt_hole_mm - 2.0).max(8.0)) * 0.5;
                let nut_r = bolt_r * 1.65;
                let nut_h = (bolt_r * 1.6).clamp(10.0, 32.0);
                let stud_z0 = neck_len - nut_h - 6.0;
                let stud_len = flg.thickness_mm + gsk_thk + bl_thk + 2.0 * nut_h + 12.0;
                let th0 = std::f64::consts::PI / (flg.bolt_count as f64);
                let (cy, cz) = (th0.cos(), th0.sin());
                let seed_pt = |z_off: f64| {
                    let b = pt_from_start(z_off);
                    [
                        b[0] + u[0] * r_bc * cy + v[0] * r_bc * cz,
                        b[1] + u[1] * r_bc * cy + v[1] * r_bc * cz,
                        b[2] + u[2] * r_bc * cy + v[2] * r_bc * cz,
                    ]
                };
                let stud_seed = format!("{body}_st0");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": bolt_r,
                        "height": stud_len,
                        "base": seed_pt(stud_z0),
                        "axis": d,
                        "operation": "new",
                        "body_name": stud_seed,
                    }),
                )?;
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": nut_r,
                        "height": nut_h,
                        "base": seed_pt(neck_len - nut_h),
                        "axis": d,
                        "operation": "join",
                        "targets": [stud_seed],
                    }),
                )?;
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": nut_r,
                        "height": nut_h,
                        "base": seed_pt(bl_z0 + bl_thk),
                        "axis": d,
                        "operation": "join",
                        "targets": [stud_seed],
                    }),
                )?;
                bl_tools.push(stud_seed.clone());
                if flg.bolt_count > 1 {
                    if let Ok(pat) = cmd(
                        "solid.pattern.circular",
                        json!({
                            "bodies": [stud_seed],
                            "axis": { "origin": start, "dir": d },
                            "count": flg.bolt_count,
                            "angle": "360 deg",
                            "body_name_template": format!("{body}_st{{i}}"),
                            "body_name_start": 1,
                        }),
                    ) {
                        if let Some(arr) = pat.get("created_bodies").and_then(|v| v.as_array()) {
                            for v in arr {
                                if let Some(n) = v.as_str() {
                                    bl_tools.push(n.to_string());
                                }
                            }
                        }
                    }
                }
            }
            cmd(
                "solid.combine",
                json!({
                    "target": body,
                    "tools": bl_tools,
                    "operation": "join",
                    "touching": "one_body",
                    "keep_tools": false,
                }),
            )?;
        }

        if with_gusset {
            let gus_h = (projection * 0.45).clamp(45.0, 100.0);
            // 半径 6 mm 筋柱中心置于 od/2 + 4 mm，内侧嵌入管壁 2 mm 保证与接管实体相连
            let r_g = od / 2.0 + 4.0;
            let mut gus_tools: Vec<String> = Vec::new();
            for (idx, dir_vec) in [u, [-u[0], -u[1], -u[2]], v, [-v[0], -v[1], -v[2]]]
                .iter()
                .enumerate()
            {
                let gb = format!("{body}_gus_{idx}");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": 6.0,
                        "height": gus_h,
                        "base": [
                            surface[0] + dir_vec[0] * r_g,
                            surface[1] + dir_vec[1] * r_g,
                            surface[2] + dir_vec[2] * r_g,
                        ],
                        "axis": d,
                        "operation": "new",
                        "body_name": gb,
                    }),
                )?;
                gus_tools.push(gb);
            }
            cmd(
                "solid.combine",
                json!({
                    "target": body,
                    "tools": gus_tools,
                    "operation": "join",
                    "touching": "one_body",
                    "keep_tools": false,
                }),
            )?;
        }

        cmd(
            "material.assign",
            json!({ "bodies": [body], "material": host_material }),
        )?;
    }

    let mut params = Map::new();
    params.insert("tag".into(), json!(tag));
    params.insert("dn".into(), json!(input.dn));
    params.insert("pipe_series".into(), json!(series));
    params.insert("pipe_od_mm".into(), json!(od));
    params.insert("pipe_thickness_mm".into(), json!(wall));
    if let Some(fs) = forged_spec {
        params.insert(
            "standard".into(),
            json!(crate::vcad_forging_data::FORGING_STD_CODE),
        );
        params.insert("forged_neck".into(), json!(true));
        params.insert("forged_large_od_mm".into(), json!(fs.large_end_od_mm));
        params.insert("forged_small_od_mm".into(), json!(fs.small_end_od_mm));
    } else {
        params.insert("standard".into(), json!(flg_std));
        params.insert("forged_neck".into(), json!(false));
    }
    params.insert("flange_standard".into(), json!(flg_std));
    params.insert("pressure_rating".into(), json!(rating));
    params.insert("flange_type".into(), json!(flg_type));
    params.insert("facing".into(), json!(facing));
    // 密封面加工尺寸（表 3.2.5-1）：M/FM/T/TG 有标准 d 与深度；RF/FF 只记录既有推导值
    if matches!(face_u.as_str(), "M" | "FM" | "T" | "TG") {
        if let Some((d_std, _, _)) = catalog::facing_dims(&rating, input.dn) {
            params.insert("facing_d_mm".into(), json!(d_std));
        }
    }
    params.insert("flange_od_mm".into(), json!(flg.od_mm));
    params.insert("flange_thickness_mm".into(), json!(flg.thickness_mm));
    params.insert("flange_rf_od_mm".into(), json!(flg.rf_od_mm));
    params.insert("with_flange".into(), json!(with_flange));
    params.insert("with_blind".into(), json!(with_blind));
    params.insert("with_gusset".into(), json!(with_gusset));
    params.insert("axial_ref".into(), json!(axial_ref));
    params.insert("axial_pos_mm".into(), json!(axial_pos_stored));
    params.insert("angle_deg".into(), json!(input.angle_deg));
    params.insert("projection_from".into(), json!(projection_from));
    params.insert("projection_mm".into(), json!(projection));
    params.insert("inner_protrusion_mm".into(), json!(inner));
    params.insert("material".into(), json!(grade));
    params.insert("body".into(), json!(body));
    params.insert("component_name".into(), json!(comp_name));
    params.insert("abs_x_mm".into(), json!(x_abs));
    let opening_state = if cut_opening && !preview && parent_body.is_some() {
        "cut"
    } else {
        "not_cut"
    };
    params.insert("bolt_circle_mm".into(), json!(flg.bolt_circle_mm));
    params.insert("bolt_count".into(), json!(flg.bolt_count));
    params.insert("opening".into(), json!(opening_state));
    // Class 系列管口自动附带 HG/T 20634-2009 螺柱规格与 HG/T 20631-2009 缠绕垫片尺寸
    let is_class_flg = flg_std.to_ascii_uppercase().contains("20615")
        || flg_std.to_ascii_uppercase().contains("9124.2")
        || flg_std.to_ascii_uppercase().contains("B16")
        || flg_std.to_ascii_uppercase().contains("ASME")
        || rating.to_ascii_uppercase().contains("CLASS")
        || rating.to_ascii_uppercase().contains("CL");
    if is_class_flg {
        if let Some(stud) = catalog::class_stud_dims(&rating, input.dn) {
            let slen = if facing.eq_ignore_ascii_case("RJ") {
                stud.rj_len_mm
            } else {
                stud.rf_len_mm
            };
            params.insert("stud_standard".into(), json!("HG/T 20634-2009"));
            params.insert(
                "stud_spec".into(),
                json!(format!("M{:.0}×{:.0}", stud.bolt_dia_mm, slen)),
            );
            params.insert("stud_dia_mm".into(), json!(stud.bolt_dia_mm));
            params.insert("stud_len_mm".into(), json!(slen));
        }
        if let Some(gsk) = catalog::class_gasket_dims(&rating, input.dn) {
            params.insert("gasket_standard".into(), json!("HG/T 20631-2009"));
            params.insert("gasket_d1_mm".into(), json!(gsk.d1_mm));
            params.insert("gasket_d3_mm".into(), json!(gsk.d3_mm));
            params.insert("gasket_d4_mm".into(), json!(gsk.d4_mm));
            params.insert("gasket_thk_mm".into(), json!(gsk.wind_thk_mm));
        }
    } else {
        if let Some(stud) = catalog::pn_stud_dims(&rating, input.dn) {
            params.insert("stud_standard".into(), json!("HG/T 20613-2009"));
            params.insert(
                "stud_spec".into(),
                json!(format!("M{:.0}×{:.0}", stud.bolt_dia_mm, stud.stud_len_mm)),
            );
            params.insert("stud_dia_mm".into(), json!(stud.bolt_dia_mm));
            params.insert("stud_len_mm".into(), json!(stud.stud_len_mm));
        }
        if let Some(gsk) = catalog::pn_gasket_dims(&rating, input.dn) {
            params.insert("gasket_standard".into(), json!("HG/T 20610-2009"));
            params.insert("gasket_d1_mm".into(), json!(gsk.d1_mm));
            params.insert("gasket_d3_mm".into(), json!(gsk.d3_mm));
            params.insert("gasket_d4_mm".into(), json!(gsk.d4_mm));
            params.insert("gasket_thk_mm".into(), json!(gsk.wind_thk_mm));
        }
    }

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

    let (revision, _) = store::commit_or_preview(&mut doc)?;
    // 壳体布尔开孔放在落盘提交之后，避免乐观锁冲突回滚时在父壳体留下永久空洞
    if cut_opening && !preview {
        if let Some(ref pbody) = parent_body {
            crate::reconcile::cut_parent_opening(json!({
                "radius": od / 2.0 - wall,
                "height": t * 4.0 + 120.0,
                "base": [
                    surface[0] - d[0] * (t * 2.0 + 60.0),
                    surface[1] - d[1] * (t * 2.0 + 60.0),
                    surface[2] - d[2] * (t * 2.0 + 60.0),
                ],
                "axis": d,
                "operation": "cut",
                "targets": [pbody],
            }))?;
        }
    }
    Ok(json!({
        "ok": true,
        "preview": preview,
        "kind": "nozzle",
        "id": id,
        "tag": tag,
        "parent_id": input.parent_id,
        "component": comp_name,
        "body": body,
        "angle_deg": input.angle_deg,
        "x_mm": x_abs,
        "flange_od_mm": flg.od_mm,
        "bolt_count": flg.bolt_count,
        "opening": opening_state,
        "note": if opening_state == "cut" { "管口已按标准法兰建模并完成壳体开孔" } else { "管口已按标准法兰建模（未切除壳体开孔）" },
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
