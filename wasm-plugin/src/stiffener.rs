//! 外压容器加强圈（扁钢 / T 型钢）—— `insert-stiffener`。
//!
//! 覆盖赛鼎容器包 4 全真空容器（V624a/b04、V624a/b023、S623-15、V613007、V623-31）
//! 常用的外置/内置扁钢（如 100×12）与 T 型钢（T80×8、T80×12、T100×10）加强圈。

use crate::catalog;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::geometry::create_component;
use crate::schema::Attachment;
use crate::store::{self, cmd};
use crate::topology;
use serde::Deserialize;
use serde_json::{json, Map, Value};

#[derive(Debug, Deserialize)]
struct StiffenerInput {
    parent_id: String,
    #[serde(default)]
    profile_type: Option<String>,
    #[serde(default)]
    side: Option<String>,
    axial_pos_mm: f64,
    #[serde(default)]
    axial_ref: Option<String>,
    #[serde(default)]
    web_height_mm: Option<f64>,
    #[serde(default)]
    web_thickness_mm: Option<f64>,
    #[serde(default)]
    flange_width_mm: Option<f64>,
    #[serde(default)]
    flange_thickness_mm: Option<f64>,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    if_revision: Option<u64>,
}

pub fn insert(raw: &Value) -> Result<Value, PluginError> {
    let input: StiffenerInput = serde_json::from_value(raw.clone())
        .map_err(|e| invalid("input", format!("参数解析失败：{e}")))?;

    let profile = input
        .profile_type
        .as_deref()
        .unwrap_or("tee")
        .to_ascii_lowercase();
    if profile != "flat" && profile != "tee" {
        return Err(invalid(
            "profile_type",
            "截面型式只能是 flat（扁钢）或 tee（T 型钢）",
        ));
    }
    let side = input
        .side
        .as_deref()
        .unwrap_or("external")
        .to_ascii_lowercase();
    if side != "external" && side != "internal" {
        return Err(invalid(
            "side",
            "布置位置只能是 external（外置）或 internal（内置）",
        ));
    }
    let axial_ref = input.axial_ref.as_deref().unwrap_or("left_tl").to_string();
    if axial_ref != "left_tl" && axial_ref != "right_tl" {
        return Err(invalid("axial_ref", "轴向基准只能是 left_tl 或 right_tl"));
    }

    let web_h = input.web_height_mm.unwrap_or(100.0);
    let web_t = input.web_thickness_mm.unwrap_or(10.0);
    let flg_w = input.flange_width_mm.unwrap_or(web_h);
    let flg_t = input.flange_thickness_mm.unwrap_or(web_t);
    if !(20.0..=500.0).contains(&web_h) {
        return Err(invalid("web_height_mm", "腹板高度需在 20 ~ 500 mm 之间"));
    }
    if !(4.0..=60.0).contains(&web_t) {
        return Err(invalid("web_thickness_mm", "腹板厚度需在 4 ~ 60 mm 之间"));
    }
    if profile == "tee" && (!(20.0..=400.0).contains(&flg_w) || !(4.0..=60.0).contains(&flg_t)) {
        return Err(invalid("flange_width_mm", "T 型钢翼缘宽/厚超出合理范围"));
    }

    let mut doc = store::open(input.if_revision)?;
    let (slot, di, t_shell, parent_grade) = {
        let assembly = doc.assembly().cloned().unwrap_or_default();
        let slots =
            topology::layout(&assembly.main_components).map_err(|e| invalid("assembly", e))?;
        let comp = assembly
            .main_components
            .iter()
            .find(|c| c.id == input.parent_id)
            .ok_or_else(|| invalid("parent_id", format!("找不到父主构件 {}", input.parent_id)))?;
        if comp.kind != "shell" {
            return Err(invalid("parent_id", "加强圈当前只支持挂在筒节（shell）上"));
        }
        let slot = slots
            .iter()
            .find(|s| s.id == comp.id)
            .cloned()
            .ok_or_else(|| invalid("parent_id", "父件缺少串联槽位"))?;
        let d = comp
            .params
            .get("diameter_mm")
            .and_then(|v| v.as_f64())
            .ok_or_else(|| invalid("parent_id", "父件缺少直径参数"))?;
        let t = comp
            .params
            .get("nominal_thickness_mm")
            .and_then(|v| v.as_f64())
            .ok_or_else(|| invalid("parent_id", "父件缺少壁厚参数"))?;
        let basis = comp
            .params
            .get("diameter_basis")
            .and_then(|v| v.as_str())
            .unwrap_or("ID");
        let di = if basis.eq_ignore_ascii_case("OD") {
            d - 2.0 * t
        } else {
            d
        };
        let pg = comp
            .params
            .get("material")
            .and_then(|v| v.as_str())
            .unwrap_or("Q345R")
            .to_string();
        (slot, di, t, pg)
    };

    if input.axial_pos_mm < 0.0 || input.axial_pos_mm > slot.length_mm {
        return Err(invalid(
            "axial_pos_mm",
            format!("轴向位置需在父筒节 0 ~ {:.1} mm 范围内", slot.length_mm),
        ));
    }
    let x_abs = if axial_ref == "right_tl" {
        slot.end_mm() - input.axial_pos_mm
    } else {
        slot.start_mm + input.axial_pos_mm
    };

    let grade = input
        .material
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .unwrap_or(parent_grade);
    let host_material = catalog::host_material(&grade)?;

    let (r_web_in, r_web_out, r_flg_in, r_flg_out) = if side == "external" {
        let r_base = di / 2.0 + t_shell;
        (
            r_base,
            r_base + web_h,
            r_base + web_h - 1.0,
            r_base + web_h + flg_t,
        )
    } else {
        let r_base = di / 2.0;
        if r_base <= web_h + flg_t + 20.0 {
            return Err(invalid(
                "web_height_mm",
                "内置加强圈高度过大，超出筒体内半径",
            ));
        }
        (
            r_base - web_h,
            r_base,
            r_base - web_h - flg_t,
            r_base - web_h + 1.0,
        )
    };

    let id = doc.next_id("stiffener");
    let tag = if profile == "tee" {
        format!("T{web_h:.0}x{web_t:.0}")
    } else {
        format!("FLAT_{web_h:.0}x{web_t:.0}")
    };
    control::progress(0.2, &format!("创建加强圈 {id}：{tag} @ X={x_abs:.0}"));

    let (_comp_id, comp_name, body) = create_component(&format!("STIFF_{tag}"))?;
    let preview = store::is_preview();

    // 1) 腹板环
    cmd(
        "solid.cylinder",
        json!({
            "radius": r_web_out,
            "height": web_t,
            "base": [x_abs - web_t / 2.0, 0.0, 0.0],
            "axis": [1.0, 0.0, 0.0],
            "operation": "new",
            "body_name": body,
        }),
    )?;
    cmd(
        "solid.cylinder",
        json!({
            "radius": r_web_in,
            "height": web_t + 20.0,
            "base": [x_abs - web_t / 2.0 - 10.0, 0.0, 0.0],
            "axis": [1.0, 0.0, 0.0],
            "operation": "cut",
            "targets": [body],
        }),
    )?;

    // 2) T 型钢翼缘环（可选）
    if profile == "tee" && !preview {
        let flg_body = format!("{body}_flg");
        cmd(
            "solid.cylinder",
            json!({
                "radius": r_flg_out,
                "height": flg_w,
                "base": [x_abs - flg_w / 2.0, 0.0, 0.0],
                "axis": [1.0, 0.0, 0.0],
                "operation": "new",
                "body_name": flg_body,
            }),
        )?;
        cmd(
            "solid.cylinder",
            json!({
                "radius": r_flg_in,
                "height": flg_w + 20.0,
                "base": [x_abs - flg_w / 2.0 - 10.0, 0.0, 0.0],
                "axis": [1.0, 0.0, 0.0],
                "operation": "cut",
                "targets": [flg_body],
            }),
        )?;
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

    if !preview {
        cmd(
            "material.assign",
            json!({ "bodies": [body], "material": host_material }),
        )?;
    }

    let mut params = Map::new();
    params.insert("profile_type".into(), json!(profile));
    params.insert("side".into(), json!(side));
    params.insert("web_height_mm".into(), json!(web_h));
    params.insert("web_thickness_mm".into(), json!(web_t));
    params.insert(
        "flange_width_mm".into(),
        json!(if profile == "tee" { flg_w } else { 0.0 }),
    );
    params.insert(
        "flange_thickness_mm".into(),
        json!(if profile == "tee" { flg_t } else { 0.0 }),
    );
    params.insert("axial_pos_mm".into(), json!(input.axial_pos_mm));
    params.insert("axial_ref".into(), json!(axial_ref));
    params.insert("abs_x_mm".into(), json!(x_abs));
    params.insert("shell_od_mm".into(), json!(di + 2.0 * t_shell));
    params.insert("material".into(), json!(grade));
    params.insert("body".into(), json!(body));
    params.insert("component_name".into(), json!(comp_name));

    doc.assembly_mut().attachments.push(Attachment {
        id: id.clone(),
        kind: "stiffener_ring".into(),
        parent_id: Some(input.parent_id.clone()),
        component: Some(comp_name.clone()),
        params,
        extra: Map::new(),
    });

    let (revision, _) = store::commit_or_preview(&mut doc)?;
    Ok(json!({
        "ok": true,
        "preview": preview,
        "kind": "stiffener_ring",
        "id": id,
        "parent_id": input.parent_id,
        "component": comp_name,
        "body": body,
        "profile_type": profile,
        "x_mm": x_abs,
        "data_revision": revision,
    }))
}
