//! 加热/伴热盘管 —— `insert-coil`（调用宿主 `solid.coil` 生成螺旋内盘管或外盘管）。
//!
//! 覆盖赛鼎容器包 4 中带蒸汽伴热内盘管/外半管盘管的粗酚槽、氨水罐、沉降槽等设备。

use crate::catalog;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::core::cad_ops::create_component;
use crate::parent_resolve::resolve_parent;
use crate::schema::Attachment;
use crate::store::{self, cmd};
use serde::Deserialize;
use serde_json::{json, Map, Value};

#[derive(Debug, Deserialize)]
struct CoilInput {
    parent_id: String,
    #[serde(default)]
    placement: Option<String>,
    #[serde(default)]
    coil_diameter_mm: Option<f64>,
    #[serde(default)]
    tube_od_mm: Option<f64>,
    #[serde(default)]
    turns: Option<f64>,
    #[serde(default)]
    pitch_mm: Option<f64>,
    #[serde(default)]
    axial_start_mm: Option<f64>,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    if_revision: Option<u64>,
}

pub fn insert(raw: &Value) -> Result<Value, PluginError> {
    let input: CoilInput = serde_json::from_value(raw.clone())
        .map_err(|e| invalid("input", format!("参数解析失败：{e}")))?;

    let placement = input
        .placement
        .as_deref()
        .unwrap_or("internal")
        .to_ascii_lowercase();
    if placement != "internal" && placement != "external" {
        return Err(invalid(
            "placement",
            "盘管位置只能是 internal（内盘管）或 external（外伴热盘管）",
        ));
    }
    let tube_od = input.tube_od_mm.unwrap_or(57.0);
    if !(14.0..=168.3).contains(&tube_od) {
        return Err(invalid("tube_od_mm", "盘管管径需在 14 ~ 168.3 mm 之间"));
    }
    let turns = input.turns.unwrap_or(8.0);
    if !(1.0..=100.0).contains(&turns) {
        return Err(invalid("turns", "盘管圈数需在 1 ~ 100 圈之间"));
    }
    let pitch = input.pitch_mm.unwrap_or((tube_od * 2.5).max(120.0));
    if pitch <= tube_od + 5.0 {
        return Err(invalid("pitch_mm", "盘管螺距必须大于管外径 + 5 mm"));
    }

    let mut doc = store::open(input.if_revision)?;
    let (parent, _) = resolve_parent(
        &doc,
        &input.parent_id,
        &["shell"],
        "盘管当前只支持挂在筒节（shell）上",
    )?;
    let slot = parent.slot;
    let di = parent.di_mm;
    let t_shell = parent.thickness_mm;

    let coil_dia = input.coil_diameter_mm.unwrap_or_else(|| {
        if placement == "external" {
            di + 2.0 * t_shell + tube_od
        } else {
            (di - 240.0).max(di * 0.72)
        }
    });
    if !(150.0..=6000.0).contains(&coil_dia) {
        return Err(invalid(
            "coil_diameter_mm",
            "盘管中心圆直径需在 150 ~ 6000 mm 之间",
        ));
    }
    let coil_len = turns * pitch;
    if let Some(explicit_start) = input.axial_start_mm {
        if !explicit_start.is_finite()
            || explicit_start < 0.0
            || explicit_start + coil_len > slot.length_mm
        {
            return Err(invalid(
                "axial_start_mm",
                format!(
                    "盘管轴向范围需落在父筒节 0 ~ {:.1} mm 内（当前盘管长 {coil_len:.1} mm）",
                    slot.length_mm
                ),
            ));
        }
    }
    let x_offset = input
        .axial_start_mm
        .unwrap_or_else(|| ((slot.length_mm - coil_len) * 0.5).max(100.0));
    let x_abs = slot.start_mm + x_offset;

    let grade = input.material.as_deref().unwrap_or("S30408");
    let host_material = catalog::host_material(grade)?;

    let id = doc.next_id("coil");
    control::progress(
        0.25,
        &format!(
            "创建{}盘管 {id}：Ø{coil_dia:.0} × {turns:.0}圈",
            if placement == "external" {
                "外"
            } else {
                "内"
            }
        ),
    );
    let (_comp_id, comp_name, body) =
        create_component(&format!("COIL_{placement}_DN{coil_dia:.0}"))?;
    let preview = store::is_preview();

    cmd(
        "solid.coil",
        json!({
            "base": [x_abs, 0.0, 0.0],
            "axis": [1.0, 0.0, 0.0],
            "diameter": coil_dia,
            "revolutions": turns,
            "pitch": pitch,
            "section": "circular",
            "section_size": tube_od,
            "operation": "new",
            "body_name": body,
        }),
    )?;

    if !preview {
        // 精细化：进出口引出直管段 + 4 排轴向支撑支架（1 排种子 + 圆形阵列，共仅增 6 次调用）
        let r_coil = coil_dia * 0.5;
        let coil_len = turns * pitch;
        let stub_len = (tube_od * 4.5).clamp(150.0, 350.0);
        let mut tools: Vec<String> = Vec::new();

        // 入口引出管（起点 x_abs 处沿 +Y 切向/径向伸出）
        let inlet_b = format!("{body}_进口管");
        cmd(
            "solid.cylinder",
            json!({
                "radius": tube_od * 0.5,
                "height": stub_len,
                "base": [x_abs, r_coil - tube_od * 0.3, 0.0],
                "axis": [0.0, 1.0, 0.0],
                "operation": "new",
                "body_name": inlet_b,
            }),
        )?;
        tools.push(inlet_b);

        // 出口引出管（终点 x_abs + coil_len 处沿 -Y 伸出）
        let outlet_b = format!("{body}_出口管");
        cmd(
            "solid.cylinder",
            json!({
                "radius": tube_od * 0.5,
                "height": stub_len,
                "base": [x_abs + coil_len, r_coil - tube_od * 0.3, 0.0],
                "axis": [0.0, -1.0, 0.0],
                "operation": "new",
                "body_name": outlet_b,
            }),
        )?;
        tools.push(outlet_b);

        // 4 排轴向支撑扁钢（径向嵌入盘管外缘 2 mm 消除零厚相切，用 1 块种子 + 圆形阵列均布 4 排）
        let bar_h = coil_len + pitch * 0.6;
        let bar_r = if placement == "external" {
            r_coil - tube_od * 0.5 - 4.0
        } else {
            r_coil + tube_od * 0.5 + 4.0
        };
        let bar_seed = format!("{body}_支架0");
        cmd(
            "solid.box",
            json!({
                "length": bar_h,
                "width": 12.0,
                "height": 40.0,
                "corner": [x_abs - pitch * 0.3, bar_r - 6.0, -20.0],
                "operation": "new",
                "body_name": bar_seed,
            }),
        )?;
        tools.push(bar_seed.clone());
        let pat = cmd(
            "solid.pattern.circular",
            json!({
                "bodies": [bar_seed],
                "axis": { "origin": [x_abs, 0.0, 0.0], "dir": [1.0, 0.0, 0.0] },
                "count": 4,
                "angle": "360 deg",
                "body_name_template": format!("{body}_支架{{i}}"),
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

        cmd(
            "solid.combine",
            json!({
                "target": body,
                "tools": tools,
                "operation": "join",
                "touching": "one_body",
                "keep_tools": false,
            }),
        )?;
        cmd(
            "material.assign",
            json!({ "bodies": [body], "material": host_material }),
        )?;
    }

    let mut params = Map::new();
    params.insert("standard".into(), json!("HG/T 20582-2020"));
    params.insert("placement".into(), json!(placement));
    params.insert("coil_diameter_mm".into(), json!(coil_dia));
    params.insert("tube_od_mm".into(), json!(tube_od));
    params.insert("turns".into(), json!(turns));
    params.insert("pitch_mm".into(), json!(pitch));
    params.insert("axial_pos_mm".into(), json!(x_offset));
    params.insert("axial_ref".into(), json!("left_tl"));
    params.insert("abs_x_mm".into(), json!(x_abs));
    params.insert("material".into(), json!(grade));
    params.insert("body".into(), json!(body));
    params.insert("component_name".into(), json!(comp_name));

    doc.assembly_mut().attachments.push(Attachment {
        id: id.clone(),
        kind: "heating_coil".into(),
        parent_id: Some(input.parent_id.clone()),
        component: Some(comp_name.clone()),
        params,
        extra: Map::new(),
    });

    let (revision, _) = store::commit_or_preview(&mut doc)?;
    Ok(json!({
        "ok": true,
        "preview": preview,
        "kind": "heating_coil",
        "placement": placement,
        "id": id,
        "parent_id": input.parent_id,
        "component": comp_name,
        "body": body,
        "coil_diameter_mm": coil_dia,
        "turns": turns,
        "x_mm": x_abs,
        "data_revision": revision,
    }))
}
