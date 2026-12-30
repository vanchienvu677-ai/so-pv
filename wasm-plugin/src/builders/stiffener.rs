//! 外压容器加强圈（扁钢 / T 型钢）—— `insert-stiffener`。
//!
//! 覆盖赛鼎容器包 4 全真空容器（V624a/b04、V624a/b023、S623-15、V613007、V623-31）
//! 常用的外置/内置扁钢（如 100×12）与 T 型钢（T80×8、T80×12、T100×10）加强圈。

use crate::catalog;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::core::cad_ops::create_component;
use crate::parent_resolve::{resolve_axial_x, resolve_parent};
use crate::schema::Attachment;
use crate::store::{self, cmd};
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
    if !matches!(profile.as_str(), "flat" | "tee" | "angle" | "i_beam") {
        return Err(invalid(
            "profile_type",
            "截面型式只能是 flat（扁钢）、angle（角钢）、tee（T 型钢）或 i_beam（工字钢）",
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
    let has_flange = profile != "flat";
    if has_flange && (!(20.0..=400.0).contains(&flg_w) || !(4.0..=60.0).contains(&flg_t)) {
        return Err(invalid("flange_width_mm", "型钢翼缘宽/厚超出合理范围"));
    }
    if has_flange && profile.eq_ignore_ascii_case("i_beam") && web_h <= 2.0 * flg_t {
        return Err(invalid(
            "web_height_mm",
            format!("工字钢腹板高度 ({web_h:.0} mm) 必须大于两倍翼缘厚度 ({:.0} mm)", 2.0 * flg_t),
        ));
    }

    let mut doc = store::open(input.if_revision)?;
    let (parent, _) = resolve_parent(
        &doc,
        &input.parent_id,
        &["shell"],
        "加强圈当前只支持挂在筒节（shell）上",
    )?;
    let di = parent.di_mm;
    let t_shell = parent.thickness_mm;
    let parent_grade = parent.material;
    let x_abs = resolve_axial_x(&parent.slot, &axial_ref, input.axial_pos_mm, "父筒节")?;

    let grade = input
        .material
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .unwrap_or(parent_grade);
    let host_material = catalog::host_material(&grade)?;

    let r_base = if side == "external" {
        di / 2.0 + t_shell
    } else {
        let rb = di / 2.0;
        let total_h = web_h + if has_flange { flg_t } else { 0.0 };
        if rb <= total_h + 20.0 {
            return Err(invalid(
                "web_height_mm",
                "内置加强圈高度过大，超出筒体内半径",
            ));
        }
        rb
    };
    let sgn = if side == "external" { 1.0 } else { -1.0 };

    let id = doc.next_id("stiffener");
    let tag = match profile.as_str() {
        "tee" => format!("T{web_h:.0}x{web_t:.0}"),
        "angle" => format!("L{web_h:.0}x{flg_w:.0}x{web_t:.0}"),
        "i_beam" => format!("I{web_h:.0}x{flg_w:.0}x{web_t:.0}"),
        _ => format!("扁钢_{web_h:.0}x{web_t:.0}"),
    };
    control::progress(0.2, &format!("创建加强圈 {id}：{tag} @ X={x_abs:.0}"));

    let (comp_id, comp_name, body) = create_component(&format!("STIFF_{tag}"))?;
    let preview = store::is_preview();

    // 按 GB/T 150.3-2024 用单张 XY 截面草图一次绕 X 轴回转成形（仅 3 次宿主调用，支持扁钢/角钢/T型钢/工字钢）
    let r0 = r_base;
    let r1 = r_base + sgn * web_h;
    let r2 = r_base + sgn * (web_h + flg_t);
    let r_in_flg = r_base + sgn * flg_t;
    let hw = web_t * 0.5;
    let hf = flg_w.max(web_t + 4.0) * 0.5;

    let pts: Vec<[f64; 2]> = match profile.as_str() {
        "tee" => vec![
            [x_abs - hw, r0],
            [x_abs + hw, r0],
            [x_abs + hw, r1],
            [x_abs + hf, r1],
            [x_abs + hf, r2],
            [x_abs - hf, r2],
            [x_abs - hf, r1],
            [x_abs - hw, r1],
        ],
        "angle" => vec![
            [x_abs - hw, r0],
            [x_abs + hw, r0],
            [x_abs + hw, r1],
            [x_abs - hw + flg_w.max(web_t + 4.0), r1],
            [x_abs - hw + flg_w.max(web_t + 4.0), r2],
            [x_abs - hw, r2],
        ],
        "i_beam" => vec![
            [x_abs - hf, r0],
            [x_abs + hf, r0],
            [x_abs + hf, r_in_flg],
            [x_abs + hw, r_in_flg],
            [x_abs + hw, r1],
            [x_abs + hf, r1],
            [x_abs + hf, r2],
            [x_abs - hf, r2],
            [x_abs - hf, r1],
            [x_abs - hw, r1],
            [x_abs - hw, r_in_flg],
            [x_abs - hf, r_in_flg],
        ],
        _ => vec![
            [x_abs - hw, r0],
            [x_abs + hw, r0],
            [x_abs + hw, r1],
            [x_abs - hw, r1],
        ],
    };

    let sk_name = format!("草图_加强圈_{comp_id}");
    cmd("sketch.create", json!({ "plane": "XY", "name": sk_name }))?;
    cmd("sketch.line", json!({ "points": pts, "closed": true }))?;
    cmd(
        "solid.revolve",
        json!({
            "sketch": sk_name,
            "axis": "X",
            "angle": "360 deg",
            "profiles": "all",
            "body_name": body,
        }),
    )?;

    if !preview {
        cmd(
            "material.assign",
            json!({ "bodies": [body], "material": host_material }),
        )?;
    }

    let mut params = Map::new();
    params.insert("standard".into(), json!("GB/T 150.3-2024"));
    params.insert("profile_type".into(), json!(profile));
    params.insert("side".into(), json!(side));
    params.insert("web_height_mm".into(), json!(web_h));
    params.insert("web_thickness_mm".into(), json!(web_t));
    params.insert(
        "flange_width_mm".into(),
        json!(if has_flange { flg_w } else { 0.0 }),
    );
    params.insert(
        "flange_thickness_mm".into(),
        json!(if has_flange { flg_t } else { 0.0 }),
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
